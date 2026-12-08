package app.mael.data.auth

import app.mael.data.net.MaelJson
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.OkHttpClient
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

class AuthRepositoryTest {
    private lateinit var server: MockWebServer
    private val store = InMemorySessionStore()
    private var clock = 1_000_000L
    private lateinit var repo: AuthRepository

    @Before fun setUp() {
        server = MockWebServer().apply { start() }
        repo = AuthRepository(store, OkHttpClient(), deviceName = "Pixel Test", now = { clock })
    }

    @After fun tearDown() = server.shutdown()

    private fun baseUrl() = server.url("/").toString()

    private fun tokens(access: String, refresh: String, expires: Int = 900) = MockResponse()
        .setHeader("Content-Type", "application/json")
        .setBody(
            """{"access_token":"$access","access_expires_in":$expires,"refresh_token":"$refresh","device_id":"dev1"}""",
        )

    @Test fun `login posts the proto body and stores the session`() = runTest {
        server.enqueue(tokens("a1", "r1"))

        val result = repo.login(baseUrl(), " me@example.com ", "pw", "123 456")

        assertEquals(LoginResult.Success, result)
        val req = server.takeRequest()
        assertEquals("/api/v1/auth/login", req.path)
        val body = MaelJson.parseToJsonElement(req.body.readUtf8()).jsonObject
        assertEquals("me@example.com", body["email"]!!.jsonPrimitive.content)
        assertEquals("pw", body["password"]!!.jsonPrimitive.content)
        assertEquals("123456", body["totp"]!!.jsonPrimitive.content)
        assertEquals("Pixel Test", body["device_name"]!!.jsonPrimitive.content)
        assertEquals("android", body["platform"]!!.jsonPrimitive.content)

        val s = store.load()!!
        assertEquals("a1", s.accessToken)
        assertEquals("r1", s.refreshToken)
        assertEquals("dev1", s.deviceId)
        assertEquals(clock + 900_000, s.accessExpiresAt)
        assertEquals(baseUrl(), s.serverUrl)
    }

    @Test fun `wrong credentials surface the server code and store nothing`() = runTest {
        server.enqueue(
            MockResponse().setResponseCode(401)
                .setBody("""{"code":"invalid_credentials","message":"Invalid email, password or code."}"""),
        )

        val result = repo.login(baseUrl(), "me@example.com", "bad", "000000")

        assertTrue(result is LoginResult.Rejected)
        assertEquals("invalid_credentials", (result as LoginResult.Rejected).code)
        assertNull(store.load())
    }

    @Test fun `rate limit carries retry_after`() = runTest {
        server.enqueue(
            MockResponse().setResponseCode(429)
                .setBody("""{"code":"rate_limited","message":"Slow down.","retry_after":30}"""),
        )
        val result = repo.login(baseUrl(), "me@example.com", "pw", "123456") as LoginResult.Rejected
        assertEquals(30L, result.retryAfterSeconds)
    }

    @Test fun `a server that is not Mael is reported as unreachable`() = runTest {
        server.enqueue(MockResponse().setResponseCode(404).setBody("<html>nope</html>"))
        assertTrue(repo.login(baseUrl(), "me@example.com", "pw", "123456") is LoginResult.Unreachable)

        server.enqueue(MockResponse().setBody("<html>a web page</html>"))
        assertTrue(repo.login(baseUrl(), "me@example.com", "pw", "123456") is LoginResult.Unreachable)
    }

    @Test fun `bad url is rejected before any request`() = runTest {
        assertEquals(LoginResult.InvalidServerUrl, repo.login("   ", "e", "p", "123456"))
        assertEquals(0, server.requestCount)
    }

    @Test fun `fresh access token is returned without a refresh`() = runTest {
        server.enqueue(tokens("a1", "r1"))
        repo.login(baseUrl(), "me@example.com", "pw", "123456")
        clock += 60_000
        assertEquals("a1", repo.accessToken())
        assertEquals(1, server.requestCount)
    }

    @Test fun `expiring access token is refreshed and the refresh token rotates`() = runTest {
        server.enqueue(tokens("a1", "r1"))
        repo.login(baseUrl(), "me@example.com", "pw", "123456")
        server.takeRequest()
        clock += 890_000 // within the 30 s skew
        server.enqueue(tokens("a2", "r2"))

        assertEquals("a2", repo.accessToken())

        val req = server.takeRequest()
        assertEquals("/api/v1/auth/refresh", req.path)
        assertEquals("r1", MaelJson.parseToJsonElement(req.body.readUtf8()).jsonObject["refresh_token"]!!.jsonPrimitive.content)
        assertEquals("r2", store.load()!!.refreshToken)
    }

    @Test fun `a stale token from a concurrent caller does not refresh twice`() = runTest {
        server.enqueue(tokens("a1", "r1"))
        repo.login(baseUrl(), "me@example.com", "pw", "123456")
        server.enqueue(tokens("a2", "r2"))

        assertEquals("a2", repo.refresh("a1"))
        assertEquals("a2", repo.refresh("a1")) // second caller saw the same 401
        assertEquals(2, server.requestCount)
    }

    @Test fun `refused refresh signs the device out`() = runTest {
        server.enqueue(tokens("a1", "r1"))
        repo.login(baseUrl(), "me@example.com", "pw", "123456")
        server.enqueue(MockResponse().setResponseCode(401).setBody("""{"code":"unauthorized","message":"Signed out."}"""))

        assertNull(repo.refresh("a1"))
        assertNull(store.load())
    }

    @Test fun `server error on refresh keeps the session`() = runTest {
        server.enqueue(tokens("a1", "r1"))
        repo.login(baseUrl(), "me@example.com", "pw", "123456")
        server.enqueue(MockResponse().setResponseCode(503))

        val error = runCatching { repo.refresh("a1") }.exceptionOrNull()
        assertNotNull(error)
        assertEquals("r1", store.load()!!.refreshToken)
    }

    @Test fun `logout tells the server and forgets the session`() = runTest {
        server.enqueue(tokens("a1", "r1"))
        repo.login(baseUrl(), "me@example.com", "pw", "123456")
        server.takeRequest()
        server.enqueue(MockResponse().setResponseCode(204))

        repo.logout()

        val req = server.takeRequest()
        assertEquals("/api/v1/auth/logout", req.path)
        assertEquals("Bearer a1", req.getHeader("Authorization"))
        assertNull(store.load())
    }

    @Test fun `logout forgets the session even when the server is down`() = runTest {
        server.enqueue(tokens("a1", "r1"))
        repo.login(baseUrl(), "me@example.com", "pw", "123456")
        server.shutdown()

        repo.logout()

        assertNull(store.load())
    }

    @Test fun `checkServer accepts a Mael health answer`() = runTest {
        server.enqueue(MockResponse().setHeader("Content-Type", "application/json").setBody("""{"status":"ok"}"""))

        val base = repo.checkServer(baseUrl())

        assertEquals(baseUrl(), base.toString())
        assertEquals("/api/v1/health", server.takeRequest().path)
    }

    @Test fun `checkServer rejects other servers, errors and bad addresses`() = runTest {
        server.enqueue(MockResponse().setBody("<html>hello</html>"))
        server.enqueue(MockResponse().setBody("""{"status":1}"""))
        server.enqueue(MockResponse().setResponseCode(500).setBody("""{"status":"down"}"""))

        assertNull(repo.checkServer(baseUrl()))
        assertNull(repo.checkServer(baseUrl()))
        assertNull(repo.checkServer(baseUrl()))
        assertNull(repo.checkServer("   "))
        server.shutdown()
        assertNull(repo.checkServer(baseUrl()))
    }
}
