package qa.secretvault;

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

    private void checkField(String label, String fixture) {
        Configurator.getInstance().setWaitForIdleTimeout(75).setWaitForSelectorTimeout(0);
        try {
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
            check(control("复制" + label).click());
            // The host checks the actual clipboard via paste after hiding the
            // field. A transient WebView toast need not appear in this tree.
            phase = "REPROMPT";
            check(!control("验证并复制").exists());
            phase = "CONFIRM";
            while (!control("复制" + label).isEnabled()) waitForUpdate(deadline);
            check(control("隐藏" + label).exists());
            phase = "HIDE";
            check(control("隐藏" + label).click());
            phase = "HIDDEN";
            while (!control("查看" + label).exists() || contains(fixture)) waitForUpdate(deadline);
            check(SystemClock.elapsedRealtime() < deadline);
        } catch (Exception ignored) {
            fail("SV_DISCLOSURE_" + phase);
        }
    }

    public void testKey() throws Exception { checkField("应用专用密钥", "DEMO_KEY_NOT_REAL"); }
    public void testSeed() throws Exception { checkField("TOTP 原始密钥", "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"); }
    public void testCodes() throws Exception { checkField("备用码 · 2 个", "0012-0034"); }
}
