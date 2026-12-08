package app.mael.data.db

import androidx.room.ColumnInfo
import androidx.room.Entity
import androidx.room.Index
import androidx.room.PrimaryKey

// Rows keep the proto object as JSON plus the columns queries need. The server is the truth and
// the JSON is exactly what it sent, so a new optional field never needs a migration here.

@Entity(tableName = "threads", indices = [Index("sort_key")])
data class ThreadRow(
    @PrimaryKey val id: String,
    @ColumnInfo(name = "account_id") val accountId: String,
    @ColumnInfo(name = "sort_key") val sortKey: Long,
    val json: String,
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
