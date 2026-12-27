//! 启动车机上其它 App（Android 走 JNI：PackageManager.getLaunchIntentForPackage + Activity.startActivity）。
//! PC 预览模式：`is_installed` 恒 true（可循环切换默认应用），`launch_*` 恒 false（由调用方弹「PC 演示」提示）。

/// 默认地图候选（第一个是「高德地图车机版」——车道级/红绿灯读秒看车机端装的是哪个包）
pub const MAP_CANDIDATES: &[(&str, &str)] = &[
    ("高德地图车机版", "com.autonavi.amapauto"),
    ("高德地图", "com.autonavi.minimap"),
    ("百度地图车机版", "com.baidu.naviauto"),
    ("百度地图", "com.baidu.BaiduMap"),
];

/// 默认音乐候选（顺序即循环切换顺序；第一个是车机自带的酷我）
pub const MUSIC_CANDIDATES: &[(&str, &str)] = &[
    ("酷我音乐车机版", "com.kuwo.kwmusiccar"),
    ("汽水音乐", "com.luna.music"),
    ("QQ音乐", "com.tencent.qqmusic"),
    ("网易云音乐", "com.netease.cloudmusic"),
    ("酷狗音乐", "com.kugou.android"),
];

pub fn is_installed(pkg: &str) -> bool {
    #[cfg(target_os = "android")]
    {
        jni_impl::installed(pkg)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = pkg;
        true
    }
}

pub fn launch_package(pkg: &str) -> bool {
    #[cfg(target_os = "android")]
    {
        jni_impl::launch(pkg)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = pkg;
        false
    }
}

/// 打开系统拨号盘（蓝牙电话入口）
pub fn launch_dialer() -> bool {
    #[cfg(target_os = "android")]
    {
        jni_impl::dial()
    }
    #[cfg(not(target_os = "android"))]
    {
        false
    }
}

#[cfg(target_os = "android")]
mod jni_impl {
    use jni::objects::{JObject, JValue};
    use jni::JavaVM;

    fn log_exc(env: &mut jni::JNIEnv, tag: &str) {
        if env.exception_check().unwrap_or(false) {
            eprintln!("[dlink] jni exception ({tag}):");
            if let Ok(s) = env.exception_occurred() {
                if let Ok(msg) = env.call_method(&s, "toString", "()Ljava/lang/String;", &[]) {
                    if let Ok(js) = msg.l() {
                        if let Ok(st) = env.get_string(&jni::objects::JString::from(js)) {
                            eprintln!("[dlink]   java ex: {}", String::from(st));
                        }
                    }
                }
            }
            let _ = env.exception_describe();
            let _ = env.exception_clear();
        }
    }

    /// 在 UI 线程上拿 JNIEnv + Activity jobject（winit android-activity 已把 vm/context 放进 ndk_context）
    fn with_activity<T>(f: impl FnOnce(&mut jni::JNIEnv, &JObject) -> Option<T>) -> Option<T> {
        let ctx = ndk_context::android_context();
        let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) }.ok()?;
        // 常驻 attach：UI 线程本来就是 attached，这里避免 guard drop 时 detach
        let mut env = vm.attach_current_thread_permanently().ok()?;
        // 清掉上一次失败留下的 pending exception，避免毒化后续调用
        log_exc(&mut env, "pre-clear");
        let activity = unsafe { JObject::from_raw(ctx.context() as jni::sys::jobject) };
        let r = f(&mut env, &activity);
        log_exc(&mut env, "post");
        r
    }

    fn launch_intent<'a>(env: &mut jni::JNIEnv<'a>, activity: &JObject, pkg: &str) -> Option<jni::objects::JObject<'a>> {
        let pm = env
            .call_method(activity, "getPackageManager", "()Landroid/content/pm/PackageManager;", &[])
            .ok()?
            .l()
            .ok()?;
        let jpkg = env.new_string(pkg).ok()?;
        let intent = env
            .call_method(
                &pm,
                "getLaunchIntentForPackage",
                "(Ljava/lang/String;)Landroid/content/Intent;",
                &[JValue::Object(&JObject::from(jpkg))],
            )
            .ok()?
            .l()
            .ok()?;
        if intent.as_raw().is_null() {
            None
        } else {
            Some(intent)
        }
    }

    pub fn installed(pkg: &str) -> bool {
        with_activity(|env, activity| launch_intent(env, activity, pkg).map(|_| true)).unwrap_or(false)
    }

    /// ndk_context 里的 context 不是 Activity（是 ContextWrapper），startActivity 必须带 FLAG_ACTIVITY_NEW_TASK
    fn add_new_task(env: &mut jni::JNIEnv, intent: &JObject) {
        let _ = env.call_method(
            intent,
            "addFlags",
            "(I)Landroid/content/Intent;",
            &[JValue::Int(0x1000_0000u32 as i32)],
        );
    }

    pub fn launch(pkg: &str) -> bool {
        // 诊断：把 JNI 结果打到 logcat（RustStdoutStderr）
        let r = with_activity(|env, activity| {
            let intent = launch_intent(env, activity, pkg)?;
            add_new_task(env, &intent);
            let res = env.call_method(activity, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&intent)]);
            match res {
                Ok(_) => Some(true),
                Err(e) => {
                    eprintln!("[dlink] jni: startActivity({pkg}) err: {e}");
                    Some(false)
                }
            }
        });
        let ok = r.unwrap_or(false);
        eprintln!("[dlink] launch_pkg {pkg} -> {ok}");
        ok
    }

    pub fn dial() -> bool {
        let r = with_activity(|env, activity| {
            let action = match env.new_string("android.intent.action.DIAL") {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("[dlink] dial new_string err: {e}");
                    return Some(false);
                }
            };
            let intent = match env.new_object("android/content/Intent", "(Ljava/lang/String;)V", &[JValue::Object(&JObject::from(action))]) {
                Ok(i) => i,
                Err(e) => {
                    eprintln!("[dlink] dial new_object err: {e}");
                    return Some(false);
                }
            };
            add_new_task(env, &intent);
            match env.call_method(activity, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&intent)]) {
                Ok(_) => Some(true),
                Err(e) => {
                    eprintln!("[dlink] dial startActivity err: {e}");
                    Some(false)
                }
            }
        })
        .unwrap_or(false);
        eprintln!("[dlink] launch_dialer -> {r}");
        r
    }
}
