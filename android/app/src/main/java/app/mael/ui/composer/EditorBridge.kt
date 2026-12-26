package app.mael.ui.composer

import app.mael.data.net.MaelJson
import app.mael.data.proto.Message
import app.mael.data.reader.httpsImageSources
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

/** `draftBody` takes `null` (not a missing key) for an absent signature or quote. */
private val PartsJson = Json { explicitNulls = true }

/** Runs a script in the editor page; the callback gets the JSON-encoded result (WebView.evaluateJavascript). */
fun interface ScriptRunner {
    fun run(script: String, result: (String?) -> Unit)
}

/** What the editor page reports (`MaelBridge.post`). */
sealed interface EditorEvent {
    data object Ready : EditorEvent
    data class Change(val empty: Boolean) : EditorEvent
    data class State(val active: Set<String>) : EditorEvent

    /** What follows an `@` being typed in the body; null when no mention is being typed. */
    data class Mention(val query: String?) : EditorEvent

    /**
     * The signature's text was edited in place for this message (its markup is unchanged): [id] is still
     * the chosen signature, [html] what it says now.
     */
    data class Signature(val id: String?, val html: String) : EditorEvent

    companion object {
        /** Parses one message of the page; anything unexpected is ignored (null). */
        fun parse(json: String): EditorEvent? = runCatching {
            val o = MaelJson.parseToJsonElement(json).jsonObject
            when (o["type"]?.jsonPrimitive?.contentOrNull) {
                "ready" -> Ready
                "change" -> Change(o["empty"]?.jsonPrimitive?.booleanOrNull ?: false)
                "state" -> State(o["active"]?.jsonArray?.mapNotNull { it.jsonPrimitive.contentOrNull }?.toSet() ?: emptySet())
                "mention" -> Mention(o["query"]?.jsonPrimitive?.contentOrNull)
                "signature" -> o["html"]?.jsonPrimitive?.contentOrNull?.let { Signature(o["id"]?.jsonPrimitive?.contentOrNull, it) }
                else -> null
            }
        }.getOrNull()
    }
}

@Serializable
data class DraftBody(val html: String, val text: String)

/** The inputs of the web composer's `draftBody` (camelCase, as in web/src/lib/compose/body.ts). */
@Serializable
data class BodyParts(
    val editorHtml: String,
    val signatureId: String?,
    val signatureHtml: String,
    val quote: String?,
    val signatureAbove: Boolean,
    val signatureDelimiter: Boolean,
)

@Serializable
data class SplitSignature(val id: String? = null, val html: String, val rest: String)

/** Toolbar commands of the editor bundle (web/src/lib/editor/bridge.ts `COMMANDS`). */
enum class EditorCommand(val wire: String) {
    Undo("undo"), Redo("redo"),
    Bold("bold"), Italic("italic"), Underline("underline"), Strike("strike"), Code("code"),
    BulletList("bulletList"), OrderedList("orderedList"), Blockquote("blockquote"),
    Link("link"), Unlink("unlink"), Color("color"), Size("size"), Clear("clear"),
}

/**
 * The native side of the editor bridge. Every call is a JSON-encoded script (`window.mael.<fn>(…)`), so no
 * value is ever spliced into code unescaped; calls made before the page says `ready` wait for it.
 */
class EditorBridge {
    @Volatile private var runner: ScriptRunner? = null
    private val ready = MutableStateFlow(false)
    private val _readies = MutableSharedFlow<Unit>(extraBufferCapacity = 4)
    private val _active = MutableStateFlow<Set<String>>(emptySet())
    private val _changes = MutableSharedFlow<EditorEvent.Change>(extraBufferCapacity = 16)

    /** Marks and blocks on at the cursor, for the toolbar. */
    val active: StateFlow<Set<String>> = _active

    /** The person edited the body. */
    val changes: SharedFlow<EditorEvent.Change> = _changes

    private val _mention = MutableStateFlow<String?>(null)

    /** The `@query` being typed in the body, or null. */
    val mention: StateFlow<String?> = _mention

    private val _signatures = MutableSharedFlow<EditorEvent.Signature>(extraBufferCapacity = 4)

    /** The person edited the signature's text in place (Edit): what this message's signature says now. */
    val signatureEdits: SharedFlow<EditorEvent.Signature> = _signatures

    /**
     * Pictures the page may load from the web: those of the person's own signature and draft text (never of
     * quoted mail, which stays blocked like any mail). Read by the editor's WebViewClient on its own thread.
     */
    @Volatile var ownImages: Set<String> = emptySet()
        private set

    private fun allowImagesOf(html: String) {
        val found = imageSources(html)
        if (found.isNotEmpty()) ownImages = ownImages + found
    }

    /** The page (re)loaded and is empty: the owner seeds it again (a new WebView after rotation). */
    val readies: SharedFlow<Unit> = _readies

    /** A page is attached (its WebView is loading the bundle); calls wait for its `ready`. */
    fun attach(runner: ScriptRunner) {
        ready.value = false
        this.runner = runner
    }

    /**
     * The WebView is gone; calls wait for the next one. With [owner], only that view's runner is dropped:
     * a replacement view may already have attached (its release can come after the new one's creation).
     */
    fun detach(owner: ScriptRunner? = null) {
        if (owner != null && runner !== owner) return
        ready.value = false
        runner = null
    }

    /** Feeds a message from the page (called on the WebView's bridge thread). */
    fun onMessage(json: String) {
        when (val e = EditorEvent.parse(json)) {
            EditorEvent.Ready -> {
                ready.value = true
                _readies.tryEmit(Unit)
            }
            is EditorEvent.Change -> _changes.tryEmit(e)
            is EditorEvent.State -> _active.value = e.active
            is EditorEvent.Signature -> _signatures.tryEmit(e)
            is EditorEvent.Mention -> _mention.value = e.query
            null -> Unit
        }
    }

    private suspend fun call(fn: String, vararg args: JsonElement): JsonElement {
        ready.first { it }
        val r = runner ?: return JsonNull
        val done = CompletableDeferred<JsonElement>()
        r.run(script(fn, *args)) { raw ->
            done.complete(raw?.let { runCatching { MaelJson.parseToJsonElement(it) }.getOrNull() } ?: JsonNull)
        }
        return done.await()
    }

    suspend fun setHtml(html: String) {
        allowImagesOf(html)
        call("setHtml", JsonPrimitive(html))
    }

    suspend fun getHtml(): String = (call("getHtml") as? JsonPrimitive)?.contentOrNull.orEmpty()

    suspend fun insertSignature(id: String?, html: String) {
        allowImagesOf(html)
        call("insertSignature", JsonPrimitive(id), JsonPrimitive(html))
    }

    suspend fun setQuote(html: String?) { call("setQuote", JsonPrimitive(html)) }

    suspend fun setTheme(dark: Boolean) { call("setTheme", JsonPrimitive(dark)) }

    suspend fun focus() { call("focus") }

    /** Runs a toolbar command; false when the page refused it (e.g. a link that is not http, https or mailto). */
    suspend fun exec(command: EditorCommand, arg: String? = null): Boolean =
        (call("exec", JsonPrimitive(command.wire), JsonPrimitive(arg)) as? JsonPrimitive)?.booleanOrNull == true

    /** Replaces the `@query` being typed with a link to the person. */
    suspend fun insertMention(name: String?, email: String): Boolean =
        (call("insertMention", JsonPrimitive(name), JsonPrimitive(email)) as? JsonPrimitive)?.booleanOrNull == true

    /** A line of text and a bullet list under it at the cursor ("Insert availability"); text stays text. */
    suspend fun insertList(lead: String, items: List<String>): Boolean =
        (call("insertList", JsonPrimitive(lead), JsonArray(items.map { JsonPrimitive(it) })) as? JsonPrimitive)?.booleanOrNull == true

    suspend fun insertImage(dataUrl: String, alt: String): Boolean =
        (call("insertImage", JsonPrimitive(dataUrl), JsonPrimitive(alt)) as? JsonPrimitive)?.booleanOrNull == true

    /** The quoted history of a reply or forward, built by the web composer's own code. */
    suspend fun quote(message: Message, bodyHtml: String?, bodyText: String?, kind: ReplyKind): String {
        val m = MaelJson.encodeToJsonElement(Message.serializer(), message)
        return (call("quote", m, JsonPrimitive(bodyHtml), JsonPrimitive(bodyText), JsonPrimitive(kind.wire)) as? JsonPrimitive)
            ?.contentOrNull.orEmpty()
    }

    suspend fun extractSignature(html: String): SplitSignature =
        MaelJson.decodeFromJsonElement(SplitSignature.serializer(), call("extractSignature", JsonPrimitive(html)))

    /** The draft's HTML and text bodies (the web composer's `draftBody`). */
    suspend fun body(signatureAbove: Boolean, signatureDelimiter: Boolean): DraftBody =
        MaelJson.decodeFromJsonElement(DraftBody.serializer(), call("body", JsonPrimitive(signatureAbove), JsonPrimitive(signatureDelimiter)))

    /** `draftBody` on explicit parts, run by the bundle: proves the app builds exactly what the web builds. */
    suspend fun draftBody(parts: BodyParts): DraftBody {
        val arg = PartsJson.encodeToJsonElement(BodyParts.serializer(), parts)
        return MaelJson.decodeFromJsonElement(DraftBody.serializer(), call("draftBody", arg))
    }

    companion object {
        /** The https picture addresses in [html], for [ownImages]. */
        fun imageSources(html: String): Set<String> = httpsImageSources(html)

        /** `window.mael.fn(a,b)` with every argument as a JSON literal (safe for any string). */
        fun script(fn: String, vararg args: JsonElement): String {
            require(fn.all { it.isLetter() }) { "not a bridge function: $fn" }
            return "window.mael.$fn(${JsonArray(args.toList()).toString().removePrefix("[").removeSuffix("]")})"
        }
    }
}
