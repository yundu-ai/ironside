package ai.yundu.ironside.demo

import ai.yundu.ironside.IronsideActivity

/**
 * Launcher entry for the demo APK.
 *
 * Matches the iOS shell (`IronsideAppDelegate.swift`), which boots the flagship
 * Daypulse app by default. Passing `EXTRA_REGISTERED_APP_NAME` still selects
 * another registered app (or an empty/unregistered name to fall back to Todo).
 */
class IronsideDemoActivity : IronsideActivity() {
    override fun registeredAppName(): String? =
        intent?.getStringExtra(EXTRA_REGISTERED_APP_NAME) ?: DEFAULT_REGISTERED_APP_NAME

    companion object {
        const val DEFAULT_REGISTERED_APP_NAME = "daypulse"
    }
}
