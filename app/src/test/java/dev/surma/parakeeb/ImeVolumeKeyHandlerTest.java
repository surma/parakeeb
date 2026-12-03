package dev.surma.parakeeb;

import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import android.view.KeyEvent;

import org.junit.Test;

public class ImeVolumeKeyHandlerTest {
    @Test
    public void volumeDownFirstPressWhileImeShown_startsTrackingAndIsConsumed() {
        assertTrue(ImeVolumeKeyHandler.shouldConsumeKeyDown(true, KeyEvent.KEYCODE_VOLUME_DOWN));
        assertTrue(ImeVolumeKeyHandler.shouldTrackVolumeDownOnKeyDown(true, KeyEvent.KEYCODE_VOLUME_DOWN, 0));
    }

    @Test
    public void repeatedVolumeDownPressWhileImeShown_isConsumedWithoutRestartingTracking() {
        assertTrue(ImeVolumeKeyHandler.shouldConsumeKeyDown(true, KeyEvent.KEYCODE_VOLUME_DOWN));
        assertFalse(ImeVolumeKeyHandler.shouldTrackVolumeDownOnKeyDown(true, KeyEvent.KEYCODE_VOLUME_DOWN, 2));
    }

    @Test
    public void volumeDownKeyUpWhileImeShown_isResolvedAndConsumed() {
        assertTrue(ImeVolumeKeyHandler.shouldConsumeKeyUp(true, KeyEvent.KEYCODE_VOLUME_DOWN));
        assertTrue(ImeVolumeKeyHandler.shouldResolveVolumeDownOnKeyUp(true, KeyEvent.KEYCODE_VOLUME_DOWN));
    }

    @Test
    public void volumeUpWhileImeShown_isNotIntercepted() {
        assertFalse(ImeVolumeKeyHandler.shouldConsumeKeyDown(true, KeyEvent.KEYCODE_VOLUME_UP));
        assertFalse(ImeVolumeKeyHandler.shouldConsumeKeyUp(true, KeyEvent.KEYCODE_VOLUME_UP));
    }

    @Test
    public void volumeKeysWhileImeHidden_areIgnored() {
        assertFalse(ImeVolumeKeyHandler.shouldConsumeKeyDown(false, KeyEvent.KEYCODE_VOLUME_DOWN));
        assertFalse(ImeVolumeKeyHandler.shouldTrackVolumeDownOnKeyDown(false, KeyEvent.KEYCODE_VOLUME_DOWN, 0));
        assertFalse(ImeVolumeKeyHandler.shouldResolveVolumeDownOnKeyUp(false, KeyEvent.KEYCODE_VOLUME_DOWN));
        assertFalse(ImeVolumeKeyHandler.shouldConsumeKeyUp(false, KeyEvent.KEYCODE_VOLUME_DOWN));

        assertFalse(ImeVolumeKeyHandler.shouldConsumeKeyDown(false, KeyEvent.KEYCODE_VOLUME_UP));
        assertFalse(ImeVolumeKeyHandler.shouldConsumeKeyUp(false, KeyEvent.KEYCODE_VOLUME_UP));
    }

    @Test
    public void nonVolumeKeys_areIgnored() {
        assertFalse(ImeVolumeKeyHandler.shouldConsumeKeyDown(true, KeyEvent.KEYCODE_A));
        assertFalse(ImeVolumeKeyHandler.shouldTrackVolumeDownOnKeyDown(true, KeyEvent.KEYCODE_A, 0));
        assertFalse(ImeVolumeKeyHandler.shouldResolveVolumeDownOnKeyUp(true, KeyEvent.KEYCODE_A));
        assertFalse(ImeVolumeKeyHandler.shouldConsumeKeyUp(true, KeyEvent.KEYCODE_A));
    }
}
