package app.ledgera.lock

/**
 * The recovery key as a person types it. The engine decides what a key is and reads it by the same
 * rules (`vault/src/recovery.rs`); these only shape the fields before it is asked.
 */
object RecoveryKeyText {
    /** Letters and digits in a key. */
    const val LENGTH = 24
    /** It is written down in groups of so many. */
    const val GROUP = 4

    /** What a field keeps of the typed or pasted text. */
    fun input(text: String, length: Int = LENGTH): String =
        text.uppercase().filter { it.isLetterOrDigit() }.take(length)

    /** The key has no letters that look like digits. */
    fun canonical(typed: String): String =
        input(typed, typed.length).replace('O', '0').replace('I', '1').replace('L', '1')
}
