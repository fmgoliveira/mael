package app.mael.data.settings

import app.mael.data.net.ApiClient
import app.mael.data.proto.Account
import app.mael.data.proto.Agenda
import app.mael.data.proto.AgendaStatus
import app.mael.data.proto.FreeSlots
import app.mael.data.proto.AccountPatch
import app.mael.data.proto.CleanupRequest
import app.mael.data.proto.CleanupResponse
import app.mael.data.proto.CreateAccountRequest
import app.mael.data.proto.Device
import app.mael.data.proto.Identity
import app.mael.data.proto.IdentityCreate
import app.mael.data.proto.IdentityPatch
import app.mael.data.proto.NewsletterPage
import app.mael.data.proto.NewsletterSort
import app.mael.data.proto.OAuthProviders
import app.mael.data.proto.OAuthStartRequest
import app.mael.data.proto.OAuthStartResponse
import app.mael.data.proto.PushStatus
import app.mael.data.proto.ReorderAccountsRequest
import app.mael.data.proto.Rule
import app.mael.data.proto.RuleOrder
import app.mael.data.proto.RuleTest
import app.mael.data.proto.Signature
import app.mael.data.proto.StatusResponse
import app.mael.data.proto.Template
import java.net.URLEncoder
import kotlinx.serialization.builtins.ListSerializer

/**
 * The settings pages' server calls (the web settings pages and `library`): accounts, addresses,
 * signatures, templates, rules, devices and push. Changes to synced rows (accounts, identities,
 * signatures) also reach the local cache through the change feed; [afterChange] asks for it now.
 */
class SettingsRepository(private val api: ApiClient, private val afterChange: suspend () -> Unit = {}) {
    private fun enc(id: String) = URLEncoder.encode(id, "UTF-8")

    private suspend fun <T> changing(block: suspend () -> T): T = block().also { runCatching { afterChange() } }

    /** The server health page (`GET /status`). */
    suspend fun status(): StatusResponse = api.get("status", StatusResponse.serializer())

    // Calendar (read-only)

    /** Which accounts share their calendar (`GET /agenda/status`). */
    suspend fun agendaStatus(): AgendaStatus = api.get("agenda/status", AgendaStatus.serializer())

    /** Events overlapping [fromMs, toMs) across the accounts (`GET /agenda`). */
    suspend fun agenda(fromMs: Long, toMs: Long): Agenda = api.get("agenda?from=$fromMs&to=$toMs", Agenda.serializer())

    /** Free slots inside working hours (`GET /agenda/free`). */
    suspend fun freeSlots(days: Int, durationMin: Int, zone: String): FreeSlots =
        api.get("agenda/free?days=$days&duration=$durationMin&limit=8&tz=${enc(zone)}", FreeSlots.serializer())

    // Accounts

    suspend fun patchAccount(id: String, patch: AccountPatch): Account =
        changing { api.patchFor("accounts/${enc(id)}", patch, AccountPatch.serializer(), Account.serializer()) }

    suspend fun orderAccounts(ids: List<String>): List<Account> = changing {
        api.putFor("accounts/order", ReorderAccountsRequest(ids), ReorderAccountsRequest.serializer(), ListSerializer(Account.serializer()))
    }

    suspend fun deleteAccount(id: String) = changing { api.delete("accounts/${enc(id)}") }

    suspend fun createAccount(request: CreateAccountRequest): Account =
        changing { api.post("accounts", request, CreateAccountRequest.serializer(), Account.serializer()) }

    suspend fun oauthProviders(): OAuthProviders = api.get("oauth/providers", OAuthProviders.serializer())

    /** The provider's consent page; [accountId] reconnects an existing account. */
    suspend fun oauthStart(provider: String, accountId: String?): String =
        api.post("oauth/$provider/start", OAuthStartRequest(accountId), OAuthStartRequest.serializer(), OAuthStartResponse.serializer()).url

    // Addresses

    suspend fun identities(): List<Identity> = api.get("identities", ListSerializer(Identity.serializer()))

    suspend fun patchIdentity(id: String, patch: IdentityPatch) = changing { api.patch("identities/${enc(id)}", patch, IdentityPatch.serializer()) }

    suspend fun deleteIdentity(id: String) = changing { api.delete("identities/${enc(id)}") }

    suspend fun addIdentity(accountId: String, name: String, email: String) = changing {
        api.post("accounts/${enc(accountId)}/identities", IdentityCreate(name, email), IdentityCreate.serializer(), Identity.serializer())
    }

    // Library

    suspend fun saveSignature(s: Signature): Signature =
        changing { api.putFor("signatures/${enc(s.id)}", s, Signature.serializer(), Signature.serializer()) }

    suspend fun deleteSignature(id: String) = changing { api.delete("signatures/${enc(id)}") }

    suspend fun templates(): List<Template> = api.get("templates", ListSerializer(Template.serializer()))

    suspend fun saveTemplate(t: Template): Template =
        changing { api.putFor("templates/${enc(t.id)}", t, Template.serializer(), Template.serializer()) }

    suspend fun deleteTemplate(id: String) = changing { api.delete("templates/${enc(id)}") }

    suspend fun rules(): List<Rule> = api.get("rules", ListSerializer(Rule.serializer())).sortedBy { it.position }

    suspend fun saveRule(r: Rule): Rule = api.putFor("rules/${enc(r.id)}", r, Rule.serializer(), Rule.serializer())

    suspend fun deleteRule(id: String) = api.delete("rules/${enc(id)}")

    suspend fun orderRules(ids: List<String>) {
        api.postIgnoring("rules/order", RuleOrder(ids), RuleOrder.serializer())
    }

    /** How many of the 200 most recent inbox conversations [r] would match. */
    suspend fun testRule(r: Rule): Int = api.post("rules/test", r, Rule.serializer(), RuleTest.serializer()).matches

    // Newsletter cleanup

    /** One page of subscription senders; [cursor] comes from the page before. */
    suspend fun newsletters(window: String, sort: NewsletterSort, account: String?, includePeople: Boolean, cursor: String?): NewsletterPage {
        val q = buildList {
            add("window=$window"); add("sort=${sort.query}")
            if (!account.isNullOrEmpty()) add("account=${enc(account)}")
            if (includePeople) add("include_people=true")
            if (cursor != null) add("cursor=${enc(cursor)}")
        }
        return api.get("senders/newsletters?" + q.joinToString("&"), NewsletterPage.serializer())
    }

    /** Unsubscribes from and/or moves to Trash the mail of [req]'s senders (never deletes for good). */
    suspend fun cleanup(req: CleanupRequest): CleanupResponse =
        api.post("senders/cleanup", req, CleanupRequest.serializer(), CleanupResponse.serializer())

    // Devices and push

    suspend fun devices(): List<Device> = api.get("auth/devices", ListSerializer(Device.serializer()))

    /** Signs out older duplicates of the same app device; answers with the devices left. */
    suspend fun pruneDevices(): List<Device> =
        api.postEmpty("auth/devices/prune", ListSerializer(Device.serializer()))

    suspend fun revokeDevice(id: String) = api.delete("auth/devices/${enc(id)}")

    suspend fun pushStatus(): PushStatus = api.get("push/status", PushStatus.serializer())
}
