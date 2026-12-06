package app.mael.data.sync

import android.content.Context
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import app.mael.MaelApp
import java.io.IOException
import java.util.concurrent.TimeUnit

/**
 * Background backup for the realtime path: sends queued ops and pulls changes. Runs every
 * 15 minutes, and once as soon as the network returns after an offline send.
 */
class SyncWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val container = (applicationContext as MaelApp).container
        if (container.auth.accessToken() == null) return Result.success()
        return try {
            container.queue.flush()
            container.engine.syncOnce()
            container.queue.settleSent()
            Result.success()
        } catch (e: IOException) {
            Result.retry()
        }
    }

    companion object {
        private val online = Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()

        /** Schedules the periodic fetch (idempotent). */
        fun schedulePeriodic(context: Context) {
            val request = PeriodicWorkRequestBuilder<SyncWorker>(15, TimeUnit.MINUTES).setConstraints(online).build()
            WorkManager.getInstance(context).enqueueUniquePeriodicWork("mael-sync", ExistingPeriodicWorkPolicy.KEEP, request)
        }

        /** Runs one sync when the device is online again. */
        fun scheduleWhenOnline(context: Context) {
            val request = OneTimeWorkRequestBuilder<SyncWorker>()
                .setConstraints(online)
                .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 30, TimeUnit.SECONDS)
                .build()
            WorkManager.getInstance(context).enqueueUniqueWork("mael-flush", ExistingWorkPolicy.KEEP, request)
        }

        fun cancelAll(context: Context) {
            WorkManager.getInstance(context).cancelUniqueWork("mael-sync")
            WorkManager.getInstance(context).cancelUniqueWork("mael-flush")
        }
    }
}
