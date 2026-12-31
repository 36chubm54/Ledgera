package app.ledgera.settings

import app.ledgera.model.AutomaticBackup
import app.ledgera.ui.inFormScene
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Where the entries went that the data of a sync group replaced. */
class ReplacedEntriesTest {
    private val path = "/data/user/0/app.ledgera/files/backups/ledgera-before-sync-1.json"

    @Test
    fun aPhoneNamesThePageInsteadOfAPathNobodyCanOpen() {
        val notices = listOf(joinedNotice("Laptop", path, false), unfinishedNotice("Laptop", path, false), recoveredNotice(path, false))
        notices.forEach {
            assertTrue("Your previous entries are kept: Settings, Data" in it, it)
            assertFalse(path in it)
        }
    }

    @Test
    fun theDesktopKeepsThePath() {
        listOf(joinedNotice("Laptop", path), unfinishedNotice("Laptop", path), recoveredNotice(path))
            .forEach { assertTrue("saved to $path" in it, it) }
        assertFalse("entries" in joinedNotice("Laptop", null, false))
    }

    @Test
    fun aCopyIsRestoredAndSavedFromItsRow() {
        val copies = listOf(AutomaticBackup("/b", 200, true), AutomaticBackup("/a", 100, false))
        val restored = mutableListOf<String>()
        val saved = mutableListOf<String>()
        inFormScene({ AutomaticBackupsSection(copies, loading = false, { restored += it.path }, { saved += it.path }) }) {
            click("Restore")
            click("Save to a file")
        }
        assertEquals(listOf("/b"), restored)
        assertEquals(listOf("/b"), saved)
    }

    @Test
    fun withoutACopyThereIsNoCard() =
        inFormScene({ AutomaticBackupsSection(emptyList(), loading = false, {}, {}) }) {
            assertFalse(shows("Entries before replacement"))
        }
}
