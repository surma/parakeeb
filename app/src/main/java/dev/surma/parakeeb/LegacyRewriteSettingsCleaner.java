package dev.surma.parakeeb;

import android.content.Context;

final class LegacyRewriteSettingsCleaner {
    private LegacyRewriteSettingsCleaner() {
    }

    static void clear(Context context) {
        context.deleteSharedPreferences("llm_settings");
        context.deleteSharedPreferences("llm_secure_settings");
        context.getSharedPreferences("ime_ui_state", Context.MODE_PRIVATE)
                .edit()
                .remove("auto_rewrite")
                .apply();
    }
}
