import android.content.Context;
import android.content.pm.*;
import android.graphics.*;
import android.graphics.drawable.Drawable;
import android.os.Looper;
import android.util.Base64;
import java.io.ByteArrayOutputStream;

public class Icons {
    public static void main(String[] args) throws Exception {
        Looper.prepareMainLooper();
        Class<?> at = Class.forName("android.app.ActivityThread");
        Object thread = at.getMethod("systemMain").invoke(null);
        PackageManager pm = ((Context) at.getMethod("getSystemContext").invoke(thread)).getPackageManager();
        for (ApplicationInfo a : pm.getInstalledApplications(PackageManager.MATCH_UNINSTALLED_PACKAGES)) {
            String label = a.packageName, icon = "";
            try {
                label = pm.getApplicationLabel(a).toString().replaceAll("[\\t\\r\\n]", " ");
                Drawable d = pm.getApplicationIcon(a);
                Bitmap b = Bitmap.createBitmap(64, 64, Bitmap.Config.ARGB_8888);
                d.setBounds(0, 0, 64, 64);
                d.draw(new Canvas(b));
                ByteArrayOutputStream o = new ByteArrayOutputStream();
                b.compress(Bitmap.CompressFormat.PNG, 100, o);
                icon = Base64.encodeToString(o.toByteArray(), Base64.NO_WRAP);
            } catch (Throwable ignored) { }
            System.out.println("APP\t" + a.packageName + "\t" + label + "\t"
                + (a.flags & ApplicationInfo.FLAG_SYSTEM) + "\t"
                + (a.flags & ApplicationInfo.FLAG_INSTALLED) + "\t" + (a.enabled ? 1 : 0) + "\t" + icon);
        }
        System.exit(0);
    }
}
