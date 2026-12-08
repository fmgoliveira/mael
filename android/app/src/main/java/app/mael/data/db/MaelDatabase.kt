package app.mael.data.db

import android.content.Context
import android.os.SystemClock
import android.util.Log
import androidx.room.Database
import androidx.room.Room
import androidx.room.RoomDatabase
import androidx.room.migration.Migration
import androidx.sqlite.db.SupportSQLiteDatabase
import app.mael.data.net.MaelJson
import app.mael.data.proto.ThreadSummary

@Database(
    entities = [ThreadRow::class, MessageRow::class, RecordRow::class, BodyRow::class, OpRow::class, MetaRow::class],
    version = 2,
    exportSchema = true,
)
abstract class MaelDatabase : RoomDatabase() {
    abstract fun mail(): MailDao

    companion object {
        fun open(context: Context): MaelDatabase =
            Room.databaseBuilder(context.applicationContext, MaelDatabase::class.java, "mael.db")
                .addMigrations(Migration1To2)
                // A cache of server data: on a schema change, re-sync instead of migrating.
                .fallbackToDestructiveMigration(dropAllTables = true)
                .build()

        fun inMemory(context: Context): MaelDatabase =
            Room.inMemoryDatabaseBuilder(context.applicationContext, MaelDatabase::class.java).build()
    }
}

/** Adds the list-filter columns and fills them from each cached thread, so no re-sync is needed. */
val Migration1To2 = object : Migration(1, 2) {
    override fun migrate(db: SupportSQLiteDatabase) {
        val start = SystemClock.elapsedRealtime()
        var n = 0
        db.execSQL("ALTER TABLE threads ADD COLUMN screened INTEGER NOT NULL DEFAULT 0")
        db.execSQL("ALTER TABLE threads ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0")
        db.execSQL("ALTER TABLE threads ADD COLUMN snoozed INTEGER NOT NULL DEFAULT 0")
        db.execSQL("ALTER TABLE threads ADD COLUMN reminder_wake INTEGER NOT NULL DEFAULT 0")
        db.execSQL("ALTER TABLE threads ADD COLUMN category TEXT NOT NULL DEFAULT ''")
        db.execSQL("ALTER TABLE threads ADD COLUMN labels TEXT NOT NULL DEFAULT ''")
        val update = db.compileStatement("UPDATE threads SET screened = ?, pinned = ?, snoozed = ?, reminder_wake = ?, category = ?, labels = ? WHERE id = ?")
        db.query("SELECT id, json FROM threads").use { c ->
            while (c.moveToNext()) {
                val row = threadRow(MaelJson.decodeFromString(ThreadSummary.serializer(), c.getString(1)))
                update.clearBindings()
                update.bindLong(1, if (row.screened) 1 else 0)
                update.bindLong(2, if (row.pinned) 1 else 0)
                update.bindLong(3, if (row.snoozed) 1 else 0)
                update.bindLong(4, if (row.reminderWake) 1 else 0)
                update.bindString(5, row.category)
                update.bindString(6, row.labels)
                update.bindString(7, c.getString(0))
                update.executeUpdateDelete()
                n++
            }
        }
        Log.i("MaelDb", "migration 1->2: $n threads in ${SystemClock.elapsedRealtime() - start} ms")
    }
}
