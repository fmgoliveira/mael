package app.mael.ui.composer

import app.mael.data.proto.Address
import org.junit.Assert.assertEquals
import org.junit.Test

/** Same cases as web/src/lib/library/templates.test.ts. */
class TemplateFillTest {
    @Test fun `fills first_name from the first recipient`() {
        val p = Address("Ann Lee", "ann@x.test")
        assertEquals("Hi Ann,", fillTemplate("Hi {first_name},", p, false))
        assertEquals("<p>Hi Ann</p>", fillTemplate("<p>Hi {first_name}</p>", p, true))
    }

    @Test fun `understands Surname, First and falls back to the address`() {
        assertEquals("Ann", firstName(Address("Lee, Ann", "a@x")))
        assertEquals("Ann", firstName(Address(null, "ann.lee@x.test")))
        assertEquals("", firstName(null))
    }

    @Test fun `leaves variables without a value and unknown ones as typed`() {
        assertEquals("Hi {first_name} {nope}", fillTemplate("Hi {first_name} {nope}", null, false))
    }

    @Test fun `escapes values in HTML so a name cannot inject markup`() {
        val p = Address("<img src=x onerror=1>", "a@x")
        assertEquals("&lt;img src=x onerror=1&gt;", fillTemplate("{name}", p, true))
        assertEquals("<img src=x onerror=1>", fillTemplate("{name}", p, false))
    }
}
