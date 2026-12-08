package app.mael.data.net

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ServerUrlTest {
    @Test fun `bare host gets https and a trailing slash`() {
        assertEquals("https://mail.example.com/", normalizeServerUrl("  mail.example.com ").toString())
    }

    @Test fun `api suffix and trailing slashes are dropped`() {
        assertEquals("https://mail.example.com/", normalizeServerUrl("https://mail.example.com/api/v1/").toString())
    }

    @Test fun `http and port are kept for local servers`() {
        assertEquals("http://10.0.2.2:8080/", normalizeServerUrl("http://10.0.2.2:8080").toString())
    }

    @Test fun `sub-path deployments keep their path`() {
        assertEquals("https://example.com/mael/", normalizeServerUrl("example.com/mael").toString())
    }

    @Test fun `api paths resolve under the base`() {
        val base = normalizeServerUrl("example.com/mael")!!
        assertEquals("https://example.com/mael/api/v1/auth/login", base.api("auth/login").toString())
    }

    @Test fun `garbage is rejected`() {
        assertNull(normalizeServerUrl(""))
        assertNull(normalizeServerUrl("ht!tp://"))
    }
}
