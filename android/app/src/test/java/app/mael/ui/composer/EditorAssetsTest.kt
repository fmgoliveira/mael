package app.mael.ui.composer

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class EditorAssetsTest {
    @Test
    fun servesOnlyTheBundle() {
        assertEquals("editor/index.html", EditorAssets.assetFor(EDITOR_ORIGIN))
        assertEquals("editor/index.html", EditorAssets.assetFor(EDITOR_ORIGIN + "index.html"))
        assertEquals("editor/editor.js", EditorAssets.assetFor(EDITOR_ORIGIN + "editor.js?v=1"))
        assertEquals("editor/InterVariable.woff2", EditorAssets.assetFor(EDITOR_ORIGIN + "InterVariable.woff2"))
        assertEquals("text/javascript", EditorAssets.mimeFor("editor/editor.js"))
        for (u in listOf(
            "https://evil.example/editor.js",
            "http://editor.mael.invalid/index.html",
            "https://editor.mael.invalid.evil.example/index.html",
            EDITOR_ORIGIN + "../databases/mael.db",
            EDITOR_ORIGIN + "..%2Fx.js",
            EDITOR_ORIGIN + "sub/x.js",
            EDITOR_ORIGIN + "secret.json",
            EDITOR_ORIGIN + "x.svg",
            "file:///android_asset/editor/index.html",
            "data:text/html,<script>1</script>",
        )) {
            assertNull(u, EditorAssets.assetFor(u))
        }
    }
}
