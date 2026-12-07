package app.mael.push

import android.content.Context
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import app.mael.MaelApp
import java.util.concurrent.TimeUnit

/**
 * Fills in a plain "New mail" notification (the conversation could not be loaded when the push came)
 * once the phone is online and the server answers. Gives up after a few hours or when it was dismissed.
 */
class PushRetryWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val account = inputData.getString(KEY_ACCOUNT) ?: return Result.success()
        val thread = inputData.getString(KEY_THREAD) ?: return Result.success()
        val push = (applicationContext as MaelApp).container.push
        return when {
            push.upgrade(NewMail(account, thread)) -> Result.success()
            runAttemptCount >= MAX_ATTEMPTS -> Result.success()
            else -> Result.retry()
        }
    }

    companion object {
        private const val KEY_ACCOUNT = "account_id"
        private const val KEY_THREAD = "thread_id"

        /** About 3 hours of exponential backoff from 20 s. */
        private const val MAX_ATTEMPTS = 10

        /** Retries [n]'s notification as soon as the network is up (one job per conversation). */
        fun schedule(context: Context, n: NewMail) {
            val request = OneTimeWorkRequestBuilder<PushRetryWorker>()
                .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
                .setInitialDelay(5, TimeUnit.SECONDS)
                .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 20, TimeUnit.SECONDS)
                .setInputData(workDataOf(KEY_ACCOUNT to n.accountId, KEY_THREAD to n.threadId))
                .build()
            WorkManager.getInstance(context).enqueueUniqueWork("mael-push-${n.threadId}", ExistingWorkPolicy.REPLACE, request)
        }
    }
}
