package dlink.binder;

import android.os.IBinder;
import android.os.Parcel;
import java.io.BufferedOutputStream;
import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.PrintStream;

/**
 * 常驻 binder 守护：由 dlink-bridge 通过
 *   CLASSPATH=/data/local/tmp/dlink-binder.jar app_process /system/bin dlink.binder.Daemon
 * 以 shell 身份常驻，stdin 每行 "tx dev fid"（或 "ping" / "quit"），
 * stdout 每行 "<status> <hexword>"（或 "pong"）。status 为 binder 返回的 exception code，
 * 0 表示成功，hexword 为 reply 的第一个 int（float 用 bits 表示）。
 *
 * 这样 dlink-bridge 不需要每条信号都 fork 一次 `service call`（每次都会拉起一个 app_process/JVM）。
 */
public class Daemon {
    /** android.os.ServiceManager 是 @hide，公开 android.jar 里没有，用反射拿 autoservice。 */
    private static IBinder getAutoservice() {
        try {
            Class<?> sm = Class.forName("android.os.ServiceManager");
            java.lang.reflect.Method m = sm.getMethod("getService", String.class);
            Object b = m.invoke(null, "autoservice");
            return (IBinder) b;
        } catch (Throwable t) {
            return null;
        }
    }

    public static void main(String[] args) {
        IBinder binder = getAutoservice();
        BufferedReader in = new BufferedReader(new InputStreamReader(System.in));
        PrintStream out = new PrintStream(new BufferedOutputStream(System.out, 4096), false);
        try {
            String line;
            while ((line = in.readLine()) != null) {
                line = line.trim();
                if (line.isEmpty()) continue;
                if (line.equals("quit")) break;
                if (line.equals("ping")) {
                    out.println(binder != null ? "pong" : "noservice");
                    out.flush();
                    continue;
                }
                if (binder == null) {
                    out.println("err 00000000");
                    out.flush();
                    continue;
                }
                try {
                    String[] p = line.split(" ");
                    int tx = Integer.parseInt(p[0]);
                    int dev = Integer.parseInt(p[1]);
                    int fid = Integer.parseInt(p[2]);
                    Parcel data = Parcel.obtain();
                    Parcel reply = Parcel.obtain();
                    try {
                        data.writeInterfaceToken("android.gui.BYDAutoServer");
                        data.writeInt(dev);
                        data.writeInt(fid);
                        boolean ok = binder.transact(tx, data, reply, 0);
                        reply.setDataPosition(0);
                        int status = reply.readInt();
                        int value = ok ? reply.readInt() : 0;
                        out.println(status + " " + Integer.toHexString(value));
                    } finally {
                        data.recycle();
                        reply.recycle();
                    }
                } catch (Throwable t) {
                    out.println("err 00000000");
                }
                out.flush();
            }
        } catch (IOException e) {
            // stdin 关闭，退出
        }
    }
}
