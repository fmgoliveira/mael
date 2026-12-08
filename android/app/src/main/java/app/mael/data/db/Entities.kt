package app.mael.data.db

import androidx.room.ColumnInfo
import androidx.room.Entity
import androidx.room.Index
import androidx.room.PrimaryKey
import app.mael.data.mail.sortKey
import app.mael.data.net.MaelJson
import app.mael.data.proto.ThreadSummary
import app.mael.data.proto.WakeReason

// Rows keep the proto object as JSON plus the columns queries need. The server is the truth and
// the JSON is exactly what it sent, so a new optional field never needs a migration here.

@Entity(tableName = "threads", indices = [Index("sort_key")])
data class ThreadRow(
    @PrimaryKey val id: String,
    @ColumnInfo(name = "account_id") val accountId: String,
    @ColumnInfo(name = "sort_key") val sortKey: Long,
    val json: String,
    // Columns the list views filter on, copied from the JSON so a view reads only its own threads.
    @ColumnInfo(defaultValue = "0") val screened: Boolean = false,
    @ColumnInfo(defaultValue = "0") val pinned: Boolean = false,
    @ColumnInfo(defaultValue = "0") val snoozed: Boolean = false,
    /** A reminder brought the thread back to the inbox. */
    @ColumnInfo(name = "reminder_wake", defaultValue = "0") val reminderWake: Boolean = false,
    /** Lower-cased category name. */
    @ColumnInfo(defaultValue = "''") val category: String = "",
    /** Label ids as `|id|id|`, matched with LIKE; a superset filter, the views re-check exactly. */
    @ColumnInfo(defaultValue = "''") val labels: String = "",
)

@Entity(tableName = "messages", indices = [Index("thread_id")])
data class MessageRow(
    @PrimaryKey val id: String,
    @ColumnInfo(name = "thread_id") val threadId: String,
    val date: Long,
    val json: String,
)

/** Small synced collections (accounts, identities, mailboxes, settings, signatures, …) by kind. */
@Entity(tableName = "records", primaryKeys = ["kind", "id"])
data class RecordRow(val kind: String, val id: String, val json: String)

@Entity(tableName = "bodies")
data class BodyRow(
    @PrimaryKey @ColumnInfo(name = "message_id") val messageId: String,
    @ColumnInfo(name = "fetched_at") val fetchedAt: Long,
    val json: String,
)

@Entity(tableName = "ops", indices = [Index("created_at")])
data class OpRow(
    @PrimaryKey val id: String,
    @ColumnInfo(name = "created_at") val createdAt: Long,
    val json: String,
    val attempts: Int,
    val sent: Boolean,
)

@Entity(tableName = "meta")
data class MetaRow(@PrimaryKey val key: String, val value: String)

/** The row for [t]: its JSON and the columns the list views filter on. */
fun threadRow(t: ThreadSummary) = ThreadRow(
    id = t.id,
    accountId = t.accountId,
    sortKey = t.sortKey,
    json = MaelJson.encodeToString(ThreadSummary.serializer(), t),
    screened = t.screened,
    pinned = t.pinned,
    snoozed = t.snoozedUntil != null,
    reminderWake = t.wakeReason == WakeReason.Reminder,
    category = t.category.name.lowercase(),
    labels = t.labels.joinToString(separator = "|", prefix = "|", postfix = "|"),
)
