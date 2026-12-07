package app.mael.data.avatars

import java.io.File
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class AvatarLoaderTest {
    @get:Rule val tmp = TemporaryFolder()

    private var clock = 1_000_000L
    private val asked = mutableListOf<String>()
    private var answers: (String) -> AvatarAnswer = { AvatarAnswer.None }

    private fun loader(dir: File? = tmp.root) = AvatarLoader(
        dir = dir,
        fetch = { asked += it; delay(10); answers(it) },
        decode = { b -> String(b).takeIf { it.startsWith("pic:") } },
        now = { clock },
    )

    @Test fun photoIsFetchedOnceAndKeptInMemory() = runBlocking {
        answers = { AvatarAnswer.Photo("pic:$it".toByteArray()) }
        val l = loader()
        assertEquals("pic:ada@example.com", l.load(" Ada@Example.com "))
        assertEquals("pic:ada@example.com", l.load("ada@example.com"))
        assertEquals("pic:ada@example.com", l.peek("ADA@example.com"))
        assertEquals(listOf("ada@example.com"), asked)
    }

    @Test fun concurrentLoadsShareOneFetch() = runBlocking {
        answers = { AvatarAnswer.Photo("pic:x".toByteArray()) }
        val l = loader()
        val got = (1..5).map { async { l.load("a@b.c") } }.awaitAll()
        assertEquals(List(5) { "pic:x" }, got)
        assertEquals(1, asked.size)
    }

    @Test fun missIsRememberedForADayAcrossRuns() = runBlocking {
        assertNull(loader().load("a@b.c"))
        assertNull(loader().load("a@b.c"))
        assertEquals(1, asked.size)
        clock += AvatarLoader.MISS_TTL + 1
        assertNull(loader().load("a@b.c"))
        assertEquals(2, asked.size)
    }

    @Test fun photoSurvivesOnDiskThenExpires() = runBlocking {
        answers = { AvatarAnswer.Photo("pic:1".toByteArray()) }
        loader().load("a@b.c")
        // A fresh loader (a new process) reads the disk; file times use the real clock, so pin ours to it.
        clock = System.currentTimeMillis()
        tmp.root.listFiles()!!.forEach { it.setLastModified(clock) }
        assertEquals("pic:1", loader().load("a@b.c"))
        assertEquals(1, asked.size)
        clock += AvatarLoader.HIT_TTL + 1
        assertEquals("pic:1", loader().load("a@b.c"))
        assertEquals(2, asked.size)
    }

    @Test fun failureIsRetriedAfterAWhileNotRemembered() = runBlocking {
        answers = { AvatarAnswer.Failed }
        val l = loader()
        assertNull(l.load("a@b.c"))
        assertNull(l.load("a@b.c"))
        assertEquals(1, asked.size)
        clock += AvatarLoader.RETRY_AFTER + 1
        answers = { AvatarAnswer.Photo("pic:2".toByteArray()) }
        assertEquals("pic:2", l.load("a@b.c"))
        assertEquals(0, tmp.root.listFiles()!!.count { it.name.endsWith(".none") })
    }

    @Test fun undecodableBytesCountAsNoPicture() = runBlocking {
        answers = { AvatarAnswer.Photo("garbage".toByteArray()) }
        val l = loader()
        assertNull(l.load("a@b.c"))
        assertNull(l.load("a@b.c"))
        assertEquals(1, asked.size)
    }

    @Test fun notAnAddressIsNeverFetched() = runBlocking {
        assertNull(loader().load(""))
        assertNull(loader().load("nobody"))
        assertEquals(emptyList<String>(), asked)
    }

    @Test fun fileNamesNeverHoldTheAddressAndClearWipesThem() = runBlocking {
        answers = { AvatarAnswer.Photo("pic:x".toByteArray()) }
        val l = loader()
        l.load("ada@example.com")
        assertEquals(0, tmp.root.listFiles()!!.count { "ada" in it.name })
        l.clear()
        assertNull(l.peek("ada@example.com"))
        assertEquals(false, tmp.root.exists())
    }
}
