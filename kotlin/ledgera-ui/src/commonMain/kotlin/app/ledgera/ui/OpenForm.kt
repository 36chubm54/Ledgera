package app.ledgera.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue

/** Shown when the entry of an open form or window is gone: the window closes. */
internal const val ENTRY_GONE_NOTICE = "Another device deleted this entry"

/** Nothing was written: what the window shows could not be brought up to date first. */
internal const val LEDGER_CHANGED_ERROR = "The ledger has changed. Check what is entered and try again"

/**
 * What a form edits as one: an amount and its currency are one field, so that half of it cannot
 * come from another device. [take] puts the field of `from` into `into`.
 */
class FormField<D>(val value: (D) -> Any?, val take: (into: D, from: D) -> D)

/**
 * An edit form that stays open while another device changes its entry. A field nobody touched
 * here takes the new value at once. A touched one keeps what was typed, and is [disputed] once
 * the other device changed it too: only then is the person asked.
 *
 * The draft itself stays with the caller; this holds the entry it is compared with.
 */
class OpenForm<D : Any>(private vararg val fields: FormField<D>) {
    private var disputedFields = emptySet<FormField<D>>()

    /** The entry as the form last saw it, null while no edit form is open. */
    var entry: D? = null
        private set

    /** A form opens on [entry]; null for the form of a new one, which follows nothing. */
    fun open(entry: D?) {
        this.entry = entry
        disputedFields = emptySet()
    }

    /** What the form shows once its entry is [now]; [now] also brings all that no field holds, its id. */
    fun follow(typed: D, now: D): D {
        val before = entry ?: return typed
        entry = now
        return fields.fold(now) { merged, field ->
            val mine = field.value(typed)
            val theirs = field.value(now)
            if (mine == field.value(before) || mine == theirs) {
                disputedFields = disputedFields - field
                merged
            } else {
                if (theirs != field.value(before)) disputedFields = disputedFields + field
                field.take(merged, typed)
            }
        }
    }

    /** Something is typed that the entry does not have. */
    fun touched(typed: D): Boolean = entry?.let { entry -> fields.any { it.value(typed) != it.value(entry) } } == true

    /** Saving [typed] would replace what another device put into the same field. */
    fun disputed(typed: D): Boolean =
        entry?.let { entry -> disputedFields.any { it.value(typed) != it.value(entry) } } == true

    /** The entry said in another way, such as its date in another format: nothing changed. */
    fun restate(change: (D) -> D) {
        entry = entry?.let(change)
    }

    /** The form drops what was typed for the entry as it is now. */
    fun takeEntry(): D? {
        disputedFields = emptySet()
        return entry
    }
}

/** An [OpenForm] together with its draft, for a dialog that keeps its fields itself. */
@Stable
class OpenFormState<D : Any> internal constructor(opened: D, private val form: OpenForm<D>) {
    private var shown by mutableStateOf(opened)
    var draft: D
        get() = shown
        set(value) {
            shown = value
            update()
        }

    var touched by mutableStateOf(false)
        private set
    var changedElsewhere by mutableStateOf(false)
        private set

    init { form.open(opened) }

    internal fun follow(now: D) {
        draft = form.follow(shown, now)
    }

    fun takeChangedVersion() {
        form.takeEntry()?.let { draft = it }
    }

    private fun update() {
        touched = form.touched(shown)
        changedElsewhere = form.disputed(shown)
    }
}

/** The form of the entry [key], filled from it as it is [now]. */
@Composable
internal fun <D : Any> rememberOpenForm(key: Any?, now: D, vararg fields: FormField<D>): OpenFormState<D> {
    val form = remember(key) { OpenFormState(now, OpenForm(*fields)) }
    LaunchedEffect(form, now) { form.follow(now) }
    return form
}
