package app.mael.ui.settings

import app.mael.data.proto.Account
import app.mael.data.proto.Action
import app.mael.data.proto.Category
import app.mael.data.proto.Condition
import app.mael.data.proto.Mailbox
import app.mael.data.proto.MailboxRole
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class TemplateTextTest {
    @Test fun `blank lines make paragraphs and single newlines breaks`() {
        assertEquals("<p>Hi {first_name},</p><p>Thanks.<br>Ana</p>", templateHtml("Hi {first_name},\n\nThanks.\nAna\n"))
    }

    @Test fun `markup typed into a template is escaped`() {
        assertEquals("<p>a &lt;b&gt; &amp; c</p>", templateHtml("a <b> & c"))
    }

    @Test fun `empty text is an empty template`() {
        assertEquals("", templateHtml("  \n\n "))
    }

    @Test fun `html round-trips back to the text that made it`() {
        val text = "Hi {name},\n\nSee you <soon> & bye.\nAna"
        assertEquals(text, templateText(templateHtml(text)))
    }

    @Test fun `other html becomes readable text`() {
        assertEquals("One\n\nTwo\nthree", templateText("<div>One</div><div>Two<br/>three</div>"))
    }
}

class RuleTextTest {
    private val rule = blankRule("r1")

    @Test fun `a blank rule needs a name and a filled condition`() {
        assertEquals("Give the rule a name.", problem(rule))
        assertEquals("Fill in every condition.", problem(rule.copy(name = "Shop")))
        assertNull(problem(rule.copy(name = "Shop", conditions = listOf(Condition.From("shop")))))
    }

    @Test fun `moves need a folder and only one place to file`() {
        val r = rule.copy(name = "x", conditions = listOf(Condition.HasAttachment(true)))
        assertEquals("Choose a folder for every action that needs one.", problem(r.copy(actions = listOf(Action.Move("")))))
        assertEquals("A rule can file a message in one place only.", problem(r.copy(actions = listOf(Action.Move("m1"), Action.Done))))
        assertNull(problem(r.copy(actions = listOf(Action.Move("m1"), Action.MarkRead))))
    }

    @Test fun `a rule reads as a sentence`() {
        val box = Mailbox("m1", "a1", "Receipts", MailboxRole.Custom, unreadCount = 0, totalCount = 0)
        val r = rule.copy(
            name = "Shop",
            matchAny = true,
            conditions = listOf(Condition.From("shop"), Condition.InCategory(Category.Newsletters)),
            actions = listOf(Action.MarkRead, Action.Move("m1")),
        )
        assertEquals("If from “shop” or is in Newsletters: mark read, move to Receipts", describe(r, emptyList<Account>(), listOf(box)))
    }

    @Test fun `every kind maps back to itself`() {
        ConditionKinds.forEach { (id, _, blank) -> assertEquals(id, kindOf(blank)) }
        ActionKinds.forEach { (id, _, blank) -> assertEquals(id, kindOf(blank)) }
    }
}
