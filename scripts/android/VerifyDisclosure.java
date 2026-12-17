package qa.secretvault;

import android.graphics.Rect;
import android.os.SystemClock;
import com.android.uiautomator.core.Configurator;
import com.android.uiautomator.core.UiObject;
import com.android.uiautomator.core.UiSelector;
import com.android.uiautomator.testrunner.UiAutomatorTestCase;

// Standalone test for the disposable API 35 emulator. Never bundled in the app.
// A full hierarchy dump waits for a second of idle UI. The TOTP countdown
// refreshes every second, which can consume the entire 15-second grant.
public final class VerifyDisclosure extends UiAutomatorTestCase {
    private final UiSelector vault = new UiSelector().packageName("com.yui100901.secretvault");

    private UiObject control(String label) {
        UiObject button = new UiObject(vault.description(label));
        return button.exists() ? button : new UiObject(vault.text(label));
    }

    // These are the only diagnostics the host may report. Never send a node,
    // an input or an exception message to the Actions log.
    private String phase;

    private void check(boolean ok) {
        if (!ok) fail("SV_DISCLOSURE_" + phase);
    }

    private void waitForUpdate(long deadline) {
        check(SystemClock.elapsedRealtime() < deadline);
        SystemClock.sleep(75);
    }

    private boolean contains(String value) {
        return new UiObject(vault.textContains(value)).exists()
            || new UiObject(vault.descriptionContains(value)).exists();
    }

    private void tap(String name) throws Exception {
        // Use the WebView node's screen coordinates just like the host taps.
        Rect bounds = control(name).getBounds();
        check(!bounds.isEmpty());
        check(getUiDevice().click(bounds.centerX(), bounds.centerY()));
    }

    private void checkField(String label, String fixture) {
        Configurator.getInstance().setWaitForIdleTimeout(75).setWaitForSelectorTimeout(0);
        try {
            // Use a fresh accessibility connection to observe the result.
            // This invocation can never tap, submit, or extend the grant.
            if ("mask".equals(getParams().getString("mode"))) {
                phase = "HIDDEN";
                long deadline = SystemClock.elapsedRealtime() + 3_000;
                while (!control("查看" + label).exists()) waitForUpdate(deadline);
                check(!control("隐藏" + label).exists() && !contains(fixture));
                return;
            }
            // The host locates the visible submit control in the current dialog
            // after focus and layout settle. Send one tap only when this runner
            // is ready, so its startup does not consume the short grant.
            phase = "SUBMIT";
            int x = Integer.parseInt(getParams().getString("submitX"));
            int y = Integer.parseInt(getParams().getString("submitY"));
            check(getUiDevice().click(x, y));

            long deadline = SystemClock.elapsedRealtime() + 12_000;
            phase = "OPEN";
            while (!control("隐藏" + label).exists()) waitForUpdate(deadline);
            // WebView can expose the new button before its adjacent text node.
            phase = "CONTENT";
            while (!contains(fixture)) waitForUpdate(deadline);

            phase = "COPY";
            tap("复制" + label);
            // Separate the two adjacent taps and let the copy callback settle.
            // The host independently checks the actual pasted value.
            SystemClock.sleep(500);
            phase = "REPROMPT";
            check(!control("验证并复制").exists());

            phase = "HIDE";
            tap("隐藏" + label);
            phase = "DEADLINE";
            check(SystemClock.elapsedRealtime() < deadline);
        } catch (Exception ignored) {
            fail("SV_DISCLOSURE_" + phase);
        }
    }

    public void testKey() throws Exception { checkField("应用专用密钥", "DEMO_KEY_NOT_REAL"); }
    public void testSeed() throws Exception { checkField("TOTP 原始密钥", "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"); }
    public void testCodes() throws Exception { checkField("备用码 · 2 个", "0012-0034"); }
}
