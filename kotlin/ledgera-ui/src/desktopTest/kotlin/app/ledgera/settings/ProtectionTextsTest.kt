package app.ledgera.settings

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class ProtectionTextsTest {
    private fun texts(folderInReach: Boolean) =
        listOf(encryptionPromise(folderInReach), noKeyStore(folderInReach)) + whatStaysReadable(folderInReach)

    @Test
    fun aPhoneIsNotToldOfDisksAndAccounts() {
        val ofComputers = listOf("disk", "SSD", "your account", "Linux", "password store")
        texts(folderInReach = false).forEach { text -> ofComputers.forEach { assertFalse(it in text, text) } }
        val computer = texts(folderInReach = true).joinToString()
        ofComputers.forEach { assertTrue(it in computer, it) }
    }

    @Test
    fun aPhoneIsToldAsMuchAsAComputer() {
        assertEquals(whatStaysReadable(folderInReach = true).size, whatStaysReadable(folderInReach = false).size)
    }
}
