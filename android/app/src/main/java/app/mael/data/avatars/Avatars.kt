package app.mael.data.avatars

import android.graphics.BitmapFactory
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import java.io.File
import java.security.MessageDigest
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext

/** What the server said about one address (`GET /api/v1/avatars?email=`). */
sealed interface AvatarAnswer {
    /** The picture's bytes. */
    class Photo(val bytes: ByteArray) : AvatarAnswer

    /** The providers have no picture (404): believed for [AvatarLoader.MISS_TTL]. */
    data object None : AvatarAnswer

    /** The network or the server failed: asked again a little later. */
    data object Failed : AvatarAnswer
}

/**
 * Senders' pictures from the Google or Microsoft address book (web `mail/avatars.ts`), kept in memory
 * and in a small disk cache so scrolling a list never asks twice. Pictures are kept for a week and
 * "no picture" for a day, like the server's own cache; a failure is retried after [RETRY_AFTER].
 * [T] is the decoded picture (an `ImageBitmap` in the app). At most three fetches run at once. [clear] forgets everything (sign-out).
 */
class AvatarLoader<T : Any>(
    private val dir: File?,
    private val fetch: suspend (email: String) -> AvatarAnswer,
    private val decode: (ByteArray) -> T?,
    private val now: () -> Long = System::currentTimeMillis,
) {
    private val photos = Lru<T>(MEMORY_ENTRIES)

    /** Address → when it was found to have no picture (or failed, for [Failed] entries). */
    private val misses = ConcurrentHashMap<String, Long>()
    private val failures = ConcurrentHashMap<String, Long>()
    private val inFlight = ConcurrentHashMap<String, CompletableDeferred<T?>>()
    private val slots = Semaphore(MAX_PARALLEL)

    /** The picture if it is already in memory: the first frame then shows it without a flash of initials. */
    fun peek(email: String): T? = photos.get(key(email))

    /** The picture for [email], or null when there is none (yet). */
    suspend fun load(email: String): T? {
        val key = key(email)
        if (key.isEmpty() || '@' !in key) return null
        photos.get(key)?.let { return it }
        val t = now()
        misses[key]?.let { if (t - it < MISS_TTL) return null else misses.remove(key) }
        failures[key]?.let { if (t - it < RETRY_AFTER) return null else failures.remove(key) }
        val mine = CompletableDeferred<T?>()
        val running = inFlight.putIfAbsent(key, mine)
        if (running != null) return running.await()
        val result = try {
            resolve(key)
        } catch (e: Exception) {
            mine.completeExceptionally(e)
            inFlight.remove(key)
            throw e
        }
        mine.complete(result)
        inFlight.remove(key)
        return result
    }

    private suspend fun resolve(key: String): T? {
        fromDisk(key)?.let { return it }
        if (misses.containsKey(key)) return null
        val answer = slots.withPermit { fetch(key) }
        return when (answer) {
            is AvatarAnswer.Photo -> {
                val image = decode(answer.bytes)
                if (image == null) {
                    remember(key, none = true)
                } else {
                    photos.put(key, image)
                    write(key, PHOTO, answer.bytes)
                }
                image
            }
            AvatarAnswer.None -> {
                remember(key, none = true)
                null
            }
            AvatarAnswer.Failed -> {
                remember(key, none = false)
                null
            }
        }
    }

    /** A picture or a "none" saved by an earlier run, while still fresh. */
    private suspend fun fromDisk(key: String): T? = withContext(Dispatchers.IO) {
        val d = dir ?: return@withContext null
        val name = hash(key)
        val photo = File(d, "$name.$PHOTO")
        val none = File(d, "$name.$NONE")
        val t = now()
        when {
            photo.exists() && t - photo.lastModified() < HIT_TTL -> {
                val image = runCatching { decode(photo.readBytes()) }.getOrNull()
                if (image != null) photos.put(key, image) else photo.delete()
                image
            }
            none.exists() && t - none.lastModified() < MISS_TTL -> {
                misses[key] = none.lastModified()
                null
            }
            else -> null
        }
    }

    private suspend fun remember(key: String, none: Boolean) {
        if (none) {
            misses[key] = now()
            write(key, NONE, ByteArray(0))
        } else {
            failures[key] = now()
        }
    }

    private suspend fun write(key: String, kind: String, bytes: ByteArray) = withContext(Dispatchers.IO) {
        val d = dir ?: return@withContext
        runCatching {
            d.mkdirs()
            val name = hash(key)
            File(d, "$name.${if (kind == PHOTO) NONE else PHOTO}").delete()
            File(d, "$name.$kind").apply { writeBytes(bytes); setLastModified(now()) }
            trim(d)
        }
    }

    /** Keeps the disk cache small: the oldest files go first. */
    private fun trim(d: File) {
        val files = d.listFiles() ?: return
        var total = files.sumOf { it.length() }
        if (total <= DISK_BYTES && files.size <= DISK_FILES) return
        var count = files.size
        for (f in files.sortedBy { it.lastModified() }) {
            if (total <= DISK_BYTES && count <= DISK_FILES) break
            total -= f.length()
            count--
            f.delete()
        }
    }

    /** Forgets every picture and answer, in memory and on disk. */
    suspend fun clear() {
        photos.clear()
        misses.clear()
        failures.clear()
        withContext(Dispatchers.IO) { dir?.deleteRecursively() }
    }

    companion object {
        const val HIT_TTL = 7L * 24 * 3600 * 1000
        const val MISS_TTL = 24L * 3600 * 1000
        const val RETRY_AFTER = 5L * 60 * 1000
        private const val MAX_PARALLEL = 3
        private const val MEMORY_ENTRIES = 200
        private const val DISK_BYTES = 8L * 1024 * 1024
        private const val DISK_FILES = 2000
        private const val PHOTO = "img"
        private const val NONE = "none"

        private fun key(email: String) = email.trim().lowercase()

        /** File names never carry the address itself. */
        private fun hash(key: String): String =
            MessageDigest.getInstance("SHA-256").digest(key.toByteArray()).joinToString("") { "%02x".format(it) }
    }
}

/** A small least-recently-used map (the decoded pictures in memory). */
private class Lru<V>(private val max: Int) {
    private val map = object : LinkedHashMap<String, V>(16, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, V>?) = size > max
    }

    @Synchronized fun get(key: String): V? = map[key]

    @Synchronized fun put(key: String, value: V) {
        map[key] = value
    }

    @Synchronized fun clear() = map.clear()
}

/** Decodes a picture at most [AVATAR_PX] across (avatars are drawn at 40dp at most). */
fun decodeAvatar(bytes: ByteArray): ImageBitmap? {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
    if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
    var sample = 1
    while (minOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= AVATAR_PX) sample *= 2
    val options = BitmapFactory.Options().apply { inSampleSize = sample }
    return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)?.let {
        it.asImageBitmap()
    }
}

private const val AVATAR_PX = 128
