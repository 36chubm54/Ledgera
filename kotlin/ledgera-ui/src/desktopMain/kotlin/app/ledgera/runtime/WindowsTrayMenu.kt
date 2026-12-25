package app.ledgera.runtime

import com.sun.jna.Function
import com.sun.jna.Native
import com.sun.jna.NativeLibrary
import com.sun.jna.Pointer
import com.sun.jna.platform.win32.WinDef
import com.sun.jna.win32.StdCallLibrary
import com.sun.jna.win32.W32APIOptions
import java.awt.EventQueue
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

/**
 * The tray menu drawn by Windows itself. AWT paints its menu items in the old grey style
 * whatever the theme is; this one has the look of the running Windows version and follows
 * its light or dark mode, read again every time the menu opens.
 */
internal class WindowsTrayMenu : TrayMenu {
    // A menu needs a window and a message loop on one thread, and it blocks that thread while open.
    private val thread: ExecutorService = Executors.newSingleThreadExecutor { task ->
        Thread(task, "ledgera-tray-menu").apply { isDaemon = true }
    }
    @Volatile
    private var owner: WinDef.HWND? = null

    override fun show(entries: List<TrayMenuEntry>) {
        thread.execute {
            runCatching { track(entries) }
                .onFailure { System.err.println("Ledgera: tray menu failed: ${it::class.simpleName}") }
                .getOrNull()
                ?.let { chosen -> EventQueue.invokeLater { chosen.action() } }
        }
    }

    private fun track(entries: List<TrayMenuEntry>): TrayMenuEntry? {
        followWindowsTheme()
        val window = owner ?: User32Menu.INSTANCE.CreateWindowExW(
            WS_EX_TOOLWINDOW, "static", "", WS_POPUP, 0, 0, 0, 0, null, null, null, null,
        ).also { owner = it } ?: return null
        val menu = User32Menu.INSTANCE.CreatePopupMenu() ?: return null
        try {
            entries.forEachIndexed { index, entry ->
                if (entry.startsGroup) User32Menu.INSTANCE.AppendMenuW(menu, MF_SEPARATOR, null, null)
                User32Menu.INSTANCE.AppendMenuW(
                    menu,
                    if (entry.enabled) MF_STRING else MF_STRING or MF_GRAYED,
                    Pointer.createConstant(index + 1L),
                    entry.label.escapeMnemonic(),
                )
            }
            val point = WinDef.POINT()
            User32Menu.INSTANCE.GetCursorPos(point)
            // Without the focus the menu would stay open after a click elsewhere.
            User32Menu.INSTANCE.SetForegroundWindow(window)
            val chosen = User32Menu.INSTANCE.TrackPopupMenuEx(
                menu, TPM_RETURNCMD or TPM_NONOTIFY or TPM_BOTTOMALIGN, point.x, point.y, window, null,
            )
            return entries.getOrNull(chosen - 1)
        } finally {
            User32Menu.INSTANCE.DestroyMenu(menu)
        }
    }

    override fun close() {
        // Closes an open menu, so that its thread gets to the clean-up.
        owner?.let { User32Menu.INSTANCE.PostMessageW(it, WM_CANCELMODE, null, null) }
        thread.execute {
            owner?.let(User32Menu.INSTANCE::DestroyWindow)
            owner = null
        }
        thread.shutdown()
    }

    /**
     * Dark menus have no documented switch: these uxtheme entries, known by number only, are what
     * Explorer and other programs use since Windows 10 1809. Where they are missing the menu is light.
     */
    private fun followWindowsTheme() {
        runCatching {
            val uxtheme = NativeLibrary.getInstance("uxtheme")
            uxtheme.ordinal(SET_PREFERRED_APP_MODE).invokeInt(arrayOf<Any>(APP_MODE_ALLOW_DARK))
            uxtheme.ordinal(REFRESH_COLOR_POLICY).invokeVoid(emptyArray<Any>())
            uxtheme.ordinal(FLUSH_MENU_THEMES).invokeVoid(emptyArray<Any>())
        }
    }

    private fun NativeLibrary.ordinal(number: Int): Function {
        val address = Kernel32Exports.INSTANCE.GetProcAddress(
            Kernel32Exports.INSTANCE.GetModuleHandleW(name),
            Pointer.createConstant(number),
        )
        return Function.getFunction(checkNotNull(address), Function.ALT_CONVENTION)
    }

    private interface User32Menu : StdCallLibrary {
        fun CreateWindowExW(
            exStyle: Int, className: String, title: String, style: Int, x: Int, y: Int, width: Int, height: Int,
            parent: WinDef.HWND?, menu: WinDef.HMENU?, instance: Pointer?, param: Pointer?,
        ): WinDef.HWND?
        fun DestroyWindow(window: WinDef.HWND): Boolean
        fun CreatePopupMenu(): WinDef.HMENU?
        fun AppendMenuW(menu: WinDef.HMENU, flags: Int, id: Pointer?, text: String?): Boolean
        fun DestroyMenu(menu: WinDef.HMENU): Boolean
        fun GetCursorPos(point: WinDef.POINT): Boolean
        fun SetForegroundWindow(window: WinDef.HWND): Boolean
        fun TrackPopupMenuEx(menu: WinDef.HMENU, flags: Int, x: Int, y: Int, window: WinDef.HWND, params: Pointer?): Int
        fun PostMessageW(window: WinDef.HWND, message: Int, wParam: Pointer?, lParam: Pointer?): Boolean

        companion object {
            val INSTANCE: User32Menu = Native.load("user32", User32Menu::class.java, W32APIOptions.UNICODE_OPTIONS)
        }
    }

    private interface Kernel32Exports : StdCallLibrary {
        fun GetModuleHandleW(name: String): Pointer?
        fun GetProcAddress(module: Pointer?, ordinal: Pointer): Pointer?

        companion object {
            val INSTANCE: Kernel32Exports =
                Native.load("kernel32", Kernel32Exports::class.java, W32APIOptions.UNICODE_OPTIONS)
        }
    }

    private companion object {
        const val WS_POPUP = 0x80000000.toInt()
        const val WS_EX_TOOLWINDOW = 0x80
        const val MF_STRING = 0x0
        const val MF_GRAYED = 0x1
        const val MF_SEPARATOR = 0x800
        const val TPM_BOTTOMALIGN = 0x20
        const val TPM_NONOTIFY = 0x80
        const val TPM_RETURNCMD = 0x100
        const val WM_CANCELMODE = 0x1F
        const val REFRESH_COLOR_POLICY = 104
        const val SET_PREFERRED_APP_MODE = 135
        const val FLUSH_MENU_THEMES = 136
        const val APP_MODE_ALLOW_DARK = 1
    }
}

/** A single `&` would underline the next letter instead of being shown. */
internal fun String.escapeMnemonic(): String = replace("&", "&&")
