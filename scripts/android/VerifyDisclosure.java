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

    private void checkField(String label, String fixture) throws Exception {
        Configurator.getInstance().setWaitForIdleTimeout(75).setWaitForSelectorTimeout(0);
        long deadline = SystemClock.elapsedRealtime() + 12_000;
        while (!control("隐藏" + label).exists()) {
            if (SystemClock.elapsedRealtime() >= deadline) fail("Field did not open");
            SystemClock.sleep(100);
        }
        // Assert only known fixture values. Do not print the accessibility tree.
        assertTrue(new UiObject(vault.textContains(fixture)).exists()
            || new UiObject(vault.descriptionContains(fixture)).exists());
        assertTrue(control("复制" + label).click());
        SystemClock.sleep(350);
        assertFalse(control("验证并复制").exists());
        assertTrue(control("隐藏" + label).click());
    }

    public void testKey() throws Exception { checkField("应用专用密钥", "DEMO_KEY_NOT_REAL"); }
    public void testSeed() throws Exception { checkField("TOTP 原始密钥", "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"); }
    public void testCodes() throws Exception { checkField("备用码 · 2 个", "0012-0034"); }
}
