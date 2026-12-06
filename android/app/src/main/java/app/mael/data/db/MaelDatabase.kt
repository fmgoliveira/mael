package app.mael.data.db

import android.content.Context
import androidx.room.Database
import androidx.room.Room
import androidx.room.RoomDatabase

@Database(
    entities = [ThreadRow::class, MessageRow::class, RecordRow::class, BodyRow::class, OpRow::class, MetaRow::class],
    version = 1,
    exportSchema = true,
)
abstract class MaelDatabase : RoomDatabase() {
    abstract fun mail(): MailDao

    companion object {
        fun open(context: Context): MaelDatabase =
            Room.databaseBuilder(context.applicationContext, MaelDatabase::class.java, "mael.db")
                // A cache of server data: on a schema change, re-sync instead of migrating.
                .fallbackToDestructiveMigration(dropAllTables = true)
                .build()

        fun inMemory(context: Context): MaelDatabase =
            Room.inMemoryDatabaseBuilder(context.applicationContext, MaelDatabase::class.java).build()
    }
}
