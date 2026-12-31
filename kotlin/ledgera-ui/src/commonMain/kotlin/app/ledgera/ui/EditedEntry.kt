package app.ledgera.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import kotlin.reflect.KProperty

/**
 * The entry a form of a screen is opened on, null for none. When Android ends the app and shows it
 * again, only the id is known at first: the form is [waiting] until [findIn] sees the entries.
 */
@Stable
internal class EditedEntry<T : Any, K : Any>(private val idOf: (T) -> K, waitingFor: K? = null) {
    private var entry by mutableStateOf<T?>(null)
    private var waitingFor by mutableStateOf(waitingFor)

    val waiting: Boolean get() = waitingFor != null
    val id: K? get() = entry?.let(idOf) ?: waitingFor

    operator fun getValue(owner: Any?, property: KProperty<*>): T? = entry

    operator fun setValue(owner: Any?, property: KProperty<*>, value: T?) {
        entry = value
        waitingFor = null
    }

    /** False when the entry that the form waits for is gone. */
    fun findIn(entries: List<T>): Boolean {
        val wanted = waitingFor ?: return true
        entry = entries.firstOrNull { idOf(it) == wanted }
        waitingFor = null
        return entry != null
    }
}

@Composable
internal fun <T : Any, K : Any> rememberEditedEntry(idOf: (T) -> K): EditedEntry<T, K> =
    rememberSaveable(saver = Saver<EditedEntry<T, K>, K>(save = { it.id }, restore = { EditedEntry(idOf, it) })) { EditedEntry(idOf) }
