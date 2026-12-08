package app.mael.data.db

import androidx.room.Dao
import androidx.room.Insert
import androidx.room.OnConflictStrategy
import androidx.room.Query
import androidx.room.RawQuery
import androidx.sqlite.db.SupportSQLiteQuery
import kotlinx.coroutines.flow.Flow

@Dao
interface MailDao {
    @Query("SELECT * FROM threads ORDER BY sort_key DESC, id DESC")
    fun threads(): Flow<List<ThreadRow>>

    /** A view's threads, newest first; the SQL is built by [RoomMailCache] from a ThreadFilter. */
    @RawQuery(observedEntities = [ThreadRow::class])
    fun threads(query: SupportSQLiteQuery): Flow<List<ThreadRow>>

    @Query("SELECT * FROM threads WHERE id = :id")
    fun threadFlow(id: String): Flow<ThreadRow?>

    @Query("SELECT * FROM threads WHERE id IN (:ids)")
    suspend fun threadsById(ids: List<String>): List<ThreadRow>

    @Query("SELECT * FROM threads WHERE id = :id")
    suspend fun thread(id: String): ThreadRow?

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun putThreads(rows: List<ThreadRow>)

    @Query("DELETE FROM threads WHERE id IN (:ids)")
    suspend fun deleteThreads(ids: List<String>)

    @Query("SELECT * FROM messages WHERE thread_id = :threadId ORDER BY date ASC, id ASC")
    fun messages(threadId: String): Flow<List<MessageRow>>

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun putMessages(rows: List<MessageRow>)

    @Query("DELETE FROM messages WHERE id IN (:ids)")
    suspend fun deleteMessages(ids: List<String>)

    @Query("DELETE FROM messages WHERE thread_id IN (:threadIds)")
    suspend fun deleteMessagesOfThreads(threadIds: List<String>)

    @Query("SELECT * FROM records WHERE kind = :kind")
    fun records(kind: String): Flow<List<RecordRow>>

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun putRecords(rows: List<RecordRow>)

    @Query("DELETE FROM records WHERE kind = :kind AND id IN (:ids)")
    suspend fun deleteRecords(kind: String, ids: List<String>)

    @Query("SELECT * FROM bodies WHERE message_id = :id")
    suspend fun body(id: String): BodyRow?

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun putBody(row: BodyRow)

    /** Keeps the [keep] most recently fetched bodies. */
    @Query("DELETE FROM bodies WHERE message_id NOT IN (SELECT message_id FROM bodies ORDER BY fetched_at DESC LIMIT :keep)")
    suspend fun trimBodies(keep: Int)

    @Query("SELECT * FROM ops ORDER BY created_at ASC")
    fun ops(): Flow<List<OpRow>>

    @Query("SELECT * FROM ops ORDER BY created_at ASC")
    suspend fun listOps(): List<OpRow>

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun putOp(row: OpRow)

    @Query("DELETE FROM ops WHERE id IN (:ids)")
    suspend fun deleteOps(ids: List<String>)

    @Query("SELECT value FROM meta WHERE `key` = :key")
    suspend fun meta(key: String): String?

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun putMeta(row: MetaRow)

    @Query("DELETE FROM threads")
    suspend fun clearThreads()

    @Query("DELETE FROM messages")
    suspend fun clearMessages()

    @Query("DELETE FROM records")
    suspend fun clearRecords()

    @Query("DELETE FROM bodies")
    suspend fun clearBodies()

    @Query("DELETE FROM ops")
    suspend fun clearOps()

    @Query("DELETE FROM meta")
    suspend fun clearMeta()

    @Query("DELETE FROM meta WHERE `key` = :key")
    suspend fun deleteMeta(key: String)
}
