# Desktop keyboard architecture

The Kotlin Desktop UI resolves shortcuts in one place and treats focused inputs as part of the shortcut context.

## Resolution order

1. Active dialog/form key handler stack (`Escape`, `Enter`), most recently pushed handler first.
2. Dialog-local form navigation (`Escape`, `Enter`, `Delete`).
3. Input policy for the focused field: `NONE`, `TEXT`, `DATE`, or `LINK`.
4. Active tab bindings.
5. Global bindings.

The preview handler is installed on `Window` so global shortcuts do not depend on a focused root node. It must return `false` for keys that are not resolved so focused text fields and dialogs can handle them normally. `ShortcutController` keeps a stack of modal key handlers; `Modifier.formKeyboardNavigation(...)` pushes one for each dialog form and pops it on dispose, while the legacy `setModalKeyHandler(...)` remains the lowest-priority fallback. The stack runs before shortcut resolution, only when `inputKind == NONE` and no autocomplete overlay is open, so `Enter` confirms (or cancels when there is no confirm action) even when focus is on a chip or button. Only unmodified `Enter`/`Escape` count: `Ctrl+Enter` and `Alt+Enter` stay available to bindings and to focused controls instead of being swallowed by the dialog. The root shell is focusable only outside modals, which prevents it from competing with the dialog scene layer.

## Context

```kotlin
data class ShortcutContext(
    val section: DesktopSection,
    val modalOpen: Boolean = false,
    val inputKind: ShortcutInputKind = ShortcutInputKind.NONE,
    val activeScope: ShortcutScope = ShortcutScope.TAB,
)
```

`ShortcutInputKind.DATE` wins when a date field and another text field both report focus. `ShortcutFocusTracker` removes disposed owners so focus cannot become stale after a dialog or screen change. `AppShell` clears only pending commands when the window loses focus; focus owners are kept because the OS deactivation does not move Compose focus, and dropping them would make the next keypress look idle while a field still owns the caret. When the window regains focus, the shell takes focus back only if no dialog is open and no text/date field is tracked.

`ShortcutInputKind.LINK` is a focused figure, chart or link between records that opens another place (`ui/FigureText.kt`). `Enter` belongs to it, and a chart also takes `Left` / `Right` to choose a column or a sector, so commands of the tab that need `NONE` (for example `Enter` = "New budget") do not run. A form under it does not take the `Enter` either.

## Binding policy

`ShortcutBinding` declares the input kinds and modal state where it is allowed:

```kotlin
ShortcutBinding(
    id = ShortcutId.REPORT_GENERATE,
    stroke = ShortcutStroke(ShortcutKey.G, ctrl = true),
    allowedInputKinds = setOf(
        ShortcutInputKind.NONE,
        ShortcutInputKind.TEXT,
        ShortcutInputKind.DATE,
    ),
    allowInModal = false,
)
```

Policy matrix:

- `Ctrl+I` / `Ctrl+E`: Operations screen, text fields, date fields, and the Operations modal.
- `Ctrl+T`: Operations transfer dialog, in text and date fields.
- `Ctrl+G`: Reports, including while a text or date field is focused.
- `Ctrl+R` / `Ctrl+T`: Analytics, in text and date fields, but not in modals.
- `Ctrl+P` / `Ctrl+W`, `Ctrl+Shift+C/X/P`, `Delete`, `Enter`, `Ctrl+Enter`, `Home`, `End`, `F2`: only with no input focused and no modal open.
- `Up` / `Down` / `Left` / `Right`: Budget and Distribution list navigation when no input is focused.
- `F1`, `F5`, `Ctrl+Shift+D`, `Ctrl+Shift+L`, `Alt+1..9`, and `Alt+Left`/`Alt+Right` (history of places): available in text and date fields.
- Android only: `Ctrl+1..9` and `Ctrl+[`/`Ctrl+]` do the same as `Alt+1..9` and `Alt+Left`/`Alt+Right`. Windows Subsystem for Android never delivers `Alt+Right` and beeps at the other strokes with `Alt`.
- `?` (`Shift+/`, `Shift+7` on a Russian layout) opens help only when no input is focused: it is a printable character, so in a text field it is typed instead.
- `Ctrl+Shift+L` cycles the interface language (`AppLanguage.next()`: ru → en → kk → ru) through the same `onLanguageChange` callback as the Settings selector, so the choice is applied and persisted identically. On a Cyrillic layout `Ctrl+Shift+Д` resolves to it.
- Any command that does not opt in with `allowInModal` is blocked while a dialog is open.

## Dispatcher and commands

`ShortcutDispatcher` resolves the binding, emits one trace entry, and invokes the action only when the binding resolves. A handler that returns `false` is recorded as an unavailable command and goes through the same recovery path as an exception. `AppShell` registers the single preview handler with `ShortcutRuntime`, and `Main.kt` installs it on `Window.onPreviewKeyEvent`; do not add a second root `onKeyEvent` handler. When `AppShell` is embedded without a runtime, it keeps the root preview handler as a test/preview fallback.

`ShortcutController` exposes a FIFO command queue through `pendingCommand`. Consecutive duplicate requests are coalesced so a command is not lost when the UI has not consumed the previous copy yet.

Distribution navigation uses the same visible-node order in the view model and the rendered tree. Collapsing a group clears a hidden selection, collapsing an item returns selection to its parent, and refresh drops stale item, subitem, expansion, and collapsed-group ids. `Escape` and `Enter` are handled in preview by `formKeyboardNavigation`, which is the single form layer for the dialog; it stays active while a text field is focused, and it is disabled while an autocomplete overlay owns input.

`ShortcutController.recoverFromFailure` clears queued commands, exposes a recoverable toast, and causes `AppShell` to restore focus to its root after the current frame (outside dialogs). It does not clear tracked focus or overlay owners: those follow focus events and disposal, and forgetting a still-focused field or an open autocomplete would make the next keypress look idle, so `Delete`/`Enter` could reach idle-only commands or confirm the dialog. A handler returns `false` only for a real unavailability; a navigation no-op (for example arrows over an empty Distribution tree) returns `true`.

`ShortcutRegistry.activeHelpRows(context)` is the source for the help dialog. It applies the same section, input-kind, modal, and active-scope rules as dispatch, so the dialog only lists commands that are active in the current context. Dialog `Enter`/`Escape` are handled by the form layer and have no registry binding, so they can never execute as tab-level commands. The help dialog is always opened with `helpShortcutContext(section)`, which forces `inputKind = NONE`; otherwise opening help from a focused field would hide every idle-only command such as `Delete` or `F2`.

## Modal and focus markers

- Each screen owns one `DisposableEffect(dialogOpen)` that calls `openModal()` / `closeModal()`.
- `DialogShortcutMarker()` is reserved for nested dialogs that are not represented by the parent screen state, such as `TagColorPickerDialog`, `DatePickerDialog`, `ShortcutHelpDialog`, and the Analytics "Other categories" dialog. The date picker also pushes its own controller-level `Enter`/`Escape` handler, so a parent form cannot confirm or cancel underneath the open picker.
- `Modifier.formKeyboardNavigation(...)` only handles local form keys; it must not mark the dialog as modal because the screen already does that. It also registers a controller-level `Enter`/`Escape` handler so confirmation works while focus sits on a chip or button; `Enter` falls back to the cancel action when the dialog has no confirm action. Both the controller handler and the modifier ignore `Ctrl`/`Alt` (the modifier also ignores `Meta`), so modified keys reach the shortcut resolver or the focused control. Up/Down always navigate the form, including from a focused text/date field, and stay inside it: if traversal would leave the form subtree, focus is moved back to the last focused field instead of landing on a dialog button. Left/Right and Delete are handled after the focused control gets the key, so text fields move the cursor or delete characters even when they are not registered with `shortcutTextInput`; form navigation and dialog delete run only when no input is focused.
- Text fields use `Modifier.shortcutTextInput()`.
- Date fields use `Modifier.shortcutDateInput()`.

## Layout normalization

`KeyEvent.toShortcutKey()` is an `expect`/`actual` mapper. The desktop implementation reads the produced character first (`KeyEvent.utf16CodePoint`, because Compose 1.11 wraps an internal key event rather than exposing the AWT event directly), then the native AWT virtual-key code when available, then Compose `Key` values. Character mapping turns `?` into `QUESTION` on a Russian layout (`Shift+7`) and Cyrillic letters such as `ш` into their Latin shortcut equivalents, so `Ctrl+Ш` resolves to `Ctrl+I`.

## Tracing

`tools/trace-hotkeys.bat` runs the registry self-check and the interactive trace. Each trace line includes `input=NONE|TEXT|DATE|LINK`, `modal=...`, the active scope, the resolved binding, `handled=...`, `handledBy=dispatcher|modal-stack|unmapped`, and an optional failure reason. Keys consumed by the dialog handler stack intentionally have no registry binding, so `binding=unresolved` with `handled=true` and `handledBy=modal-stack` means the dialog handled them. The registry report is written to `kotlin/ledgera-ui/build/reports/hotkeys/registry-trace.txt`.
