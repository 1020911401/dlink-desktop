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

/// 动态枚举车机上「有桌面入口」的应用：(显示名, 包名)。PC 预览返回空（走固定候选表）。
pub fn installed_launcher_apps() -> Vec<(String, String)> {
    #[cfg(target_os = "android")]
    {
        jni_impl::launcher_apps()
    }
    #[cfg(not(target_os = "android"))]
    {
        Vec::new()
    }
}

/// 应用名/包名像不像「地图 / 导航」：车机上装的地图五花八门（高德车机版 / 百度 / 厂商定制），
/// 固定候选表认不出时用名字关键词兜底。
pub fn looks_like_map(label: &str, pkg: &str) -> bool {
    label.contains("地图")
        || label.contains("导航")
        || pkg.contains("autonavi")
        || pkg.contains("naviauto")
        || pkg.contains("baidu.BaiduMap")
        || pkg.contains("tencent.map")
}

/// 同上：像不像音乐播放器
pub fn looks_like_music(label: &str, pkg: &str) -> bool {
    label.contains("音乐")
        || label.contains("汽水")
        || pkg.contains("music")
        || pkg.contains("kugou")
        || pkg.contains("luna.music")
}

/// 车机上可选的地图候选：动态枚举（装了什么就能选什么）+ 固定候选表兜底。
/// PC 预览无 JNI 枚举 → 结果就是固定候选表（测试按此断言）。
pub fn map_candidates() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (l, p) in installed_launcher_apps() {
        if looks_like_map(&l, &p) && !out.iter().any(|(_, q)| *q == p) {
            out.push((l, p));
        }
    }
    for (n, p) in MAP_CANDIDATES {
        if !out.iter().any(|(_, q)| q == p) && is_installed(p) {
            out.push((n.to_string(), p.to_string()));
        }
    }
    if out.is_empty() {
        out.extend(MAP_CANDIDATES.iter().map(|(n, p)| (n.to_string(), p.to_string())));
    }
    out
}

/// 车机上可选的音乐候选：动态枚举 + 固定候选表兜底（同上）
pub fn music_candidates() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (l, p) in installed_launcher_apps() {
        if looks_like_music(&l, &p) && !out.iter().any(|(_, q)| *q == p) {
            out.push((l, p));
        }
    }
    for (n, p) in MUSIC_CANDIDATES {
        if !out.iter().any(|(_, q)| q == p) && is_installed(p) {
            out.push((n.to_string(), p.to_string()));
        }
    }
    if out.is_empty() {
        out.extend(MUSIC_CANDIDATES.iter().map(|(n, p)| (n.to_string(), p.to_string())));
    }
    out
}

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
/// 应用外部私有目录（`/sdcard/Android/data/com.dlink.desktop/files`）：app 能写、bridge（shell 身份）能读，
/// 用来放自更新下载的 update.apk。非 Android / 拿不到 → None。
pub fn external_files_dir() -> Option<String> {
    #[cfg(target_os = "android")]
    {
        jni_impl::external_files_dir()
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

/// 卡片（窗口）方式启动：`ActivityOptions.setLaunchBounds(Rect)`（居中 card_w×card_h 像素）。
/// 仅当车机 ROM 打开 freeform / 多窗口能力时生效；不支持时系统一般会忽略 bounds，等同全屏（仍能打开）。
pub fn launch_package_in_card(pkg: &str, card_w: i32, card_h: i32) -> bool {
    #[cfg(target_os = "android")]
    {
        jni_impl::launch_card(pkg, card_w, card_h)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (pkg, card_w, card_h);
        false
    }
}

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

/// 打开系统「默认应用 → 主屏幕」选择页（让用户把本应用设为默认桌面；app 不能自己设）
pub fn open_home_settings() -> bool {
    #[cfg(target_os = "android")]
    {
        if jni_impl::open_settings("android.settings.HOME_SETTINGS", None) {
            true
        } else {
            jni_impl::open_settings("android.settings.MANAGE_DEFAULT_APPS_SETTINGS", None)
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        false
    }
}

/// 当前默认主屏幕是不是本应用（resolveActivity(ACTION_MAIN + CATEGORY_HOME) 的包名对比）。PC → None
pub fn is_default_home() -> Option<bool> {
    #[cfg(target_os = "android")]
    {
        jni_impl::is_default_home()
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

/// 取消本应用的「默认主屏幕」偏好（clearPackagePreferredActivities）；Android 10+ 可能无效，之后应打开系统选择页
pub fn clear_home_default() -> bool {
    #[cfg(target_os = "android")]
    {
        jni_impl::clear_home_default()
    }
    #[cfg(not(target_os = "android"))]
    {
        false
    }
}

/// 打开系统「开发者选项」页面（引导开启 USB/无线调试）
pub fn open_developer_settings() -> bool {
    #[cfg(target_os = "android")]
    {
        jni_impl::open_settings("android.settings.APPLICATION_DEVELOPMENT_SETTINGS", None)
    }
    #[cfg(not(target_os = "android"))]
    {
        false
    }
}

/// 打开本应用的系统详情页（权限/存储/默认桌面都在这里）
pub fn open_app_details() -> bool {
    #[cfg(target_os = "android")]
    {
        jni_impl::open_settings("android.settings.APPLICATION_DETAILS_SETTINGS", Some("package:com.dlink.desktop"))
    }
    #[cfg(not(target_os = "android"))]
    {
        false
    }
}

/// 读系统「USB 调试」开关（Settings.Global.ADB_ENABLED）。PC / 读不到返回 None。
pub fn adb_enabled() -> Option<bool> {
    #[cfg(target_os = "android")]
    {
        jni_impl::global_int("adb_enabled")
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

/// 读系统「无线调试」开关（Settings.Global.ADB_WIFI_ENABLED，Android 11+；旧系统读不到 → None）
pub fn wireless_adb_enabled() -> Option<bool> {
    #[cfg(target_os = "android")]
    {
        jni_impl::global_int("adb_wifi_enabled")
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

/// 用系统浏览器/下载器打开一个 URL（安卓：Intent ACTION_VIEW + http(s) data；PC：返回 false）
pub fn open_url(url: &str) -> bool {
    #[cfg(target_os = "android")]
    {
        jni_impl::open_url(url)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = url;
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

    /// 列出车机上带桌面入口的应用：ResolveInfo.loadLabel(pm) 拿显示名，activityInfo.packageName 拿包名。
    /// 只读（不启动任何东西），失败一律返回空表走固定候选兜底。
    pub fn launcher_apps() -> Vec<(String, String)> {
        with_activity(|env, activity| {
            let pm = env
                .call_method(activity, "getPackageManager", "()Landroid/content/pm/PackageManager;", &[])
                .ok()?
                .l()
                .ok()?;
            let main = env.new_string("android.intent.action.MAIN").ok()?;
            let intent = env
                .new_object("android/content/Intent", "(Ljava/lang/String;)V", &[JValue::Object(&JObject::from(main))])
                .ok()?;
            let cat = env.new_string("android.intent.category.LAUNCHER").ok()?;
            env.call_method(
                &intent,
                "addCategory",
                "(Ljava/lang/String;)Landroid/content/Intent;",
                &[JValue::Object(&JObject::from(cat))],
            )
            .ok()?;
            let list = env
                .call_method(
                    &pm,
                    "queryIntentActivities",
                    "(Landroid/content/Intent;I)Ljava/util/List;",
                    &[JValue::Object(&intent), JValue::Int(0)],
                )
                .ok()?
                .l()
                .ok()?;
            let size = env.call_method(&list, "size", "()I", &[]).ok()?.i().ok()?;
            let mut out: Vec<(String, String)> = Vec::new();
            for i in 0..size {
                let ri = match env.call_method(&list, "get", "(I)Ljava/lang/Object;", &[JValue::Int(i)]).ok().and_then(|v| v.l().ok()) {
                    Some(x) => x,
                    None => continue,
                };
                let label: String = match env
                    .call_method(&ri, "loadLabel", "(Landroid/content/pm/PackageManager;)Ljava/lang/CharSequence;", &[JValue::Object(&pm)])
                    .ok()
                    .and_then(|v| v.l().ok())
                    .and_then(|lbl| env.call_method(&lbl, "toString", "()Ljava/lang/String;", &[]).ok())
                    .and_then(|s| s.l().ok())
                {
                    Some(s) => {
                        let js = jni::objects::JString::from(s);
                        env.get_string(&js).map(String::from).unwrap_or_default()
                    }
                    None => String::new(),
                };
                let pkg: String = match env
                    .get_field(&ri, "activityInfo", "Landroid/content/pm/ActivityInfo;")
                    .ok()
                    .and_then(|v| v.l().ok())
                    .and_then(|ai| env.get_field(&ai, "packageName", "Ljava/lang/String;").ok())
                    .and_then(|v| v.l().ok())
                {
                    Some(p) => {
                        let js = jni::objects::JString::from(p);
                        env.get_string(&js).map(String::from).unwrap_or_default()
                    }
                    None => String::new(),
                };
                if !pkg.is_empty() {
                    out.push((label, pkg));
                }
            }
            Some(out)
        })
        .unwrap_or_default()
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

    pub fn external_files_dir() -> Option<String> {
        with_activity(|env, activity| {
            let f = env
                .call_method(activity, "getExternalFilesDir", "(Ljava/lang/String;)Ljava/io/File;", &[JValue::Object(&JObject::null())])
                .ok()?
                .l()
                .ok()?;
            if f.as_raw().is_null() {
                return None;
            }
            let p = env.call_method(&f, "getAbsolutePath", "()Ljava/lang/String;", &[]).ok()?.l().ok()?;
            let js = jni::objects::JString::from(p);
            env.get_string(&js).ok().map(String::from)
        })
    }

    /// 屏幕像素尺寸：Resources.getDisplayMetrics() → widthPixels/heightPixels
    fn screen_size(env: &mut jni::JNIEnv, activity: &JObject) -> Option<(i32, i32)> {
        let res = env.call_method(activity, "getResources", "()Landroid/content/res/Resources;", &[]).ok()?.l().ok()?;
        let dm = env.call_method(&res, "getDisplayMetrics", "()Landroid/util/DisplayMetrics;", &[]).ok()?.l().ok()?;
        let w = env.get_field(&dm, "widthPixels", "I").ok()?.i().ok()?;
        let h = env.get_field(&dm, "heightPixels", "I").ok()?.i().ok()?;
        Some((w, h))
    }

    /// 卡片式启动：`ActivityOptions.makeBasic().setLaunchBounds(Rect 居中 card_w×card_h)` →
    /// `startActivity(intent, options.toBundle())`；任何一步失败都回退普通 startActivity（全屏），保证能打开。
    pub fn launch_card(pkg: &str, card_w: i32, card_h: i32) -> bool {
        let r = with_activity(|env, activity| {
            let intent = launch_intent(env, activity, pkg)?;
            add_new_task(env, &intent);
            let (sw, sh) = screen_size(env, activity).unwrap_or((1920, 1080));
            let w = card_w.clamp(320, sw);
            let h = card_h.clamp(240, sh);
            let x = (sw - w) / 2;
            let y = (sh - h) / 2;
            let bounds_ok = (|| -> Option<()> {
                let rect = env.new_object(
                    "android/graphics/Rect",
                    "(IIII)V",
                    &[JValue::Int(x), JValue::Int(y), JValue::Int(x + w), JValue::Int(y + h)],
                ).ok()?;
                let opts = env.call_static_method("android/app/ActivityOptions", "makeBasic", "()Landroid/app/ActivityOptions;", &[]).ok()?.l().ok()?;
                let _ = env.call_method(&opts, "setLaunchBounds", "(Landroid/graphics/Rect;)Landroid/app/ActivityOptions;", &[JValue::Object(&rect)]);
                let b = env.call_method(&opts, "toBundle", "()Landroid/os/Bundle;", &[]).ok()?.l().ok()?;
                env.call_method(activity, "startActivity", "(Landroid/content/Intent;Landroid/os/Bundle;)V", &[JValue::Object(&intent), JValue::Object(&b)]).ok()?;
                Some(())
            })().is_some();
            if bounds_ok {
                eprintln!("[dlink] launch_card {pkg} bounds={x},{y} {w}x{h} (screen {sw}x{sh})");
                return Some(true);
            }
            eprintln!("[dlink] launch_card {pkg} bounds 失败 → 回落全屏 startActivity");
            match env.call_method(activity, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&intent)]) {
                Ok(_) => Some(true),
                Err(e) => {
                    eprintln!("[dlink] jni: startActivity(card fallback) err: {e}");
                    Some(false)
                }
            }
        });
        let ok = r.unwrap_or(false);
        if !ok {
            eprintln!("[dlink] launch_card {pkg} -> false");
        }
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

    /// 用 action 起一个系统设置页；data 非空时 setData(Uri.parse(data))
    pub fn open_settings(action: &str, data: Option<&str>) -> bool {
        let r = with_activity(|env, activity| {
            let jact = env.new_string(action).ok()?;
            let intent = env
                .new_object("android/content/Intent", "(Ljava/lang/String;)V", &[JValue::Object(&JObject::from(jact))])
                .ok()?;
            if let Some(d) = data {
                let jd = env.new_string(d).ok()?;
                let uri = env
                    .call_static_method("android/net/Uri", "parse", "(Ljava/lang/String;)Landroid/net/Uri;", &[JValue::Object(&JObject::from(jd))])
                    .ok()?
                    .l()
                    .ok()?;
                let _ = env.call_method(&intent, "setData", "(Landroid/net/Uri;)Landroid/content/Intent;", &[JValue::Object(&uri)]);
            }
            add_new_task(env, &intent);
            match env.call_method(activity, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&intent)]) {
                Ok(_) => Some(true),
                Err(e) => {
                    eprintln!("[dlink] open_settings({action}) err: {e}");
                    Some(false)
                }
            }
        });
        r.unwrap_or(false)
    }

    /// Settings.Global.getInt(contentResolver, key, -1) != 0
    pub fn global_int(key: &str) -> Option<bool> {
        with_activity(|env, activity| {
            let cr = env.call_method(activity, "getContentResolver", "()Landroid/content/ContentResolver;", &[]).ok()?.l().ok()?;
            let jkey = env.new_string(key).ok()?;
            let v = env
                .call_static_method(
                    "android/provider/Settings$Global",
                    "getInt",
                    "(Landroid/content/ContentResolver;Ljava/lang/String;I)I",
                    &[JValue::Object(&cr), JValue::Object(&JObject::from(jkey)), JValue::Int(-1)],
                )
                .ok()?
                .i()
                .ok()?;
            if v < 0 {
                None
            } else {
                Some(v != 0)
            }
        })
    }

    /// 默认主屏幕是否本应用：resolveActivity(ACTION_MAIN + CATEGORY_HOME, MATCH_DEFAULT_ONLY)
    pub fn is_default_home() -> Option<bool> {
        with_activity(|env, activity| {
            let pm = env.call_method(activity, "getPackageManager", "()Landroid/content/pm/PackageManager;", &[]).ok()?.l().ok()?;
            let jact = env.new_string("android.intent.action.MAIN").ok()?;
            let intent = env.new_object("android/content/Intent", "(Ljava/lang/String;)V", &[JValue::Object(&JObject::from(jact))]).ok()?;
            let cat = env.new_string("android.intent.category.HOME").ok()?;
            env.call_method(&intent, "addCategory", "(Ljava/lang/String;)Landroid/content/Intent;", &[JValue::Object(&JObject::from(cat))]).ok()?;
            let ri = env
                .call_method(&pm, "resolveActivity", "(Landroid/content/Intent;I)Landroid/content/pm/ResolveInfo;", &[JValue::Object(&intent), JValue::Int(0x0001_0000)])
                .ok()?
                .l()
                .ok()?;
            if ri.as_raw().is_null() {
                return Some(false);
            }
            let ai = env.get_field(&ri, "activityInfo", "Landroid/content/pm/ActivityInfo;").ok()?.l().ok()?;
            let pkg_obj = env.get_field(&ai, "packageName", "Ljava/lang/String;").ok()?.l().ok()?;
            let js = jni::objects::JString::from(pkg_obj);
            let name: String = env.get_string(&js).ok()?.into();
            Some(name == "com.dlink.desktop")
        })
    }

    /// clearPackagePreferredActivities("com.dlink.desktop")：把本应用的默认主屏幕偏好清掉
    pub fn clear_home_default() -> bool {
        with_activity(|env, activity| {
            let pm = env.call_method(activity, "getPackageManager", "()Landroid/content/pm/PackageManager;", &[]).ok()?.l().ok()?;
            let jpkg = env.new_string("com.dlink.desktop").ok()?;
            let r = env.call_method(&pm, "clearPackagePreferredActivities", "(Ljava/lang/String;)V", &[JValue::Object(&JObject::from(jpkg))]);
            Some(r.is_ok())
        })
        .unwrap_or(false)
    }

    /// Intent ACTION_VIEW + Uri.parse(url) → 系统浏览器/下载器（用于打开新版 APK 下载链接）
    pub fn open_url(url: &str) -> bool {
        let r = with_activity(|env, activity| {
            let jurl = env.new_string(url).ok()?;
            let uri = env
                .call_static_method(
                    "android/net/Uri",
                    "parse",
                    "(Ljava/lang/String;)Landroid/net/Uri;",
                    &[JValue::Object(&JObject::from(jurl))],
                )
                .ok()?
                .l()
                .ok()?;
            let action = env.new_string("android.intent.action.VIEW").ok()?;
            let intent = env
                .new_object("android/content/Intent", "(Ljava/lang/String;)V", &[JValue::Object(&JObject::from(action))])
                .ok()?;
            env.call_method(
                &intent,
                "setData",
                "(Landroid/net/Uri;)Landroid/content/Intent;",
                &[JValue::Object(&uri)],
            )
            .ok()?;
            add_new_task(env, &intent);
            match env.call_method(activity, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&intent)]) {
                Ok(_) => Some(true),
                Err(e) => {
                    eprintln!("[dlink] open_url startActivity err: {e}");
                    Some(false)
                }
            }
        });
        let ok = r.unwrap_or(false);
        eprintln!("[dlink] open_url -> {ok}");
        ok
    }
}
