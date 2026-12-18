package org.parley.android

import android.Manifest
import android.app.Activity
import android.webkit.CookieManager
import app.tauri.annotation.Command
import app.tauri.annotation.Permission
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin

/**
 * The microphone permission (asked through the base class's checkPermissions and
 * requestPermissions under the alias "microphone") and clearing the web view's cookies once
 * publik's sign-in page has ended.
 */
@TauriPlugin(
    permissions = [
        Permission(strings = [Manifest.permission.RECORD_AUDIO], alias = "microphone"),
    ]
)
class ParleyPlugin(private val activity: Activity) : Plugin(activity) {
    @Command
    fun clearCookies(invoke: Invoke) {
        val cookies = CookieManager.getInstance()
        cookies.removeAllCookies {
            cookies.flush()
            invoke.resolve()
        }
    }
}
