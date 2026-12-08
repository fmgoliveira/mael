package app.mael.data.db

import android.content.ContentValues
import android.database.sqlite.SQLiteDatabase
import androidx.room.testing.MigrationTestHelper
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.mael.data.mail.sortKey
import app.mael.data.net.MaelJson
import app.mael.data.proto.Address
import app.mael.data.proto.Category
import app.mael.data.proto.ThreadSummary
import app.mael.data.proto.WakeReason
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** A version 1 cache (threads as JSON only) keeps its threads and gains the list-filter columns. */
@RunWith(AndroidJUnit4::class)
class Migration1To2Test {
    @get:Rule
    val helper = MigrationTestHelper(InstrumentationRegistry.getInstrumentation(), MaelDatabase::class.java)

    private fun thread(id: String, labels: List<String>, category: Category = Category.People) = ThreadSummary(
        id = id,
        accountId = "a1",
        subject = "Subject $id",
        participants = listOf(Address("Ana", "ana@example.com")),
        snippet = "Snippet $id",
        lastDate = 1_000,
        unread = true,
        pinned = false,
        category = category,
        labels = labels,
        hasAttachments = false,
        messageCount = 1,
    )

    private val threads = listOf(
        thread("plain", listOf("in")),
        thread("pinned", listOf("in", "work")).copy(pinned = true),
        thread("news", listOf("in"), Category.Newsletters).copy(screened = true),
        thread("snoozed", listOf("ar")).copy(snoozedUntil = 9, wakeReason = WakeReason.Reminder),
        thread("bare", emptyList()),
    )

    @Test
    fun fillsTheNewColumnsFromEachThreadsJson() {
        helper.createDatabase(DB, 1).use { db ->
            for (t in threads) {
                db.insert(
                    "threads",
                    SQLiteDatabase.CONFLICT_REPLACE,
                    ContentValues().apply {
                        put("id", t.id)
                        put("account_id", t.accountId)
                        put("sort_key", t.sortKey)
                        put("json", MaelJson.encodeToString(ThreadSummary.serializer(), t))
                    },
                )
            }
        }

        // Also checks the migrated schema against 2.json.
        val db = helper.runMigrationsAndValidate(DB, 2, true, Migration1To2)
        val got = mutableMapOf<String, List<Any>>()
        db.query("SELECT id, screened, pinned, snoozed, reminder_wake, category, labels FROM threads").use { c ->
            while (c.moveToNext()) {
                got[c.getString(0)] = listOf(c.getInt(1), c.getInt(2), c.getInt(3), c.getInt(4), c.getString(5), c.getString(6))
            }
        }
        db.close()

        assertEquals(
            mapOf(
                "plain" to listOf(0, 0, 0, 0, "people", "|in|"),
                "pinned" to listOf(0, 1, 0, 0, "people", "|in|work|"),
                "news" to listOf(1, 0, 0, 0, "newsletters", "|in|"),
                "snoozed" to listOf(0, 0, 1, 1, "people", "|ar|"),
                "bare" to listOf(0, 0, 0, 0, "people", "||"),
            ),
            got,
        )
    }

    private companion object {
        const val DB = "migration-test.db"
    }
}
