package app.mael.data.auth

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import app.mael.data.net.MaelJson
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map

private val Context.authStore: DataStore<Preferences> by preferencesDataStore(name = "auth")
private val SESSION = stringPreferencesKey("session")

/**
 * Keeps the [Session] in DataStore, encrypted with AES-256-GCM under a key that never leaves the
 * Android Keystore. The key is not exportable, so a copied app-data backup cannot be decrypted
 * elsewhere; if decryption fails (key lost after a restore) the session is treated as signed out.
 */
class KeystoreSessionStore(context: Context, private val crypto: SessionCrypto = KeystoreCrypto()) :
    SessionStore {
    private val store = context.applicationContext.authStore

    override val session: Flow<Session?> = store.data.map { prefs -> prefs[SESSION]?.let(::decode) }

    override suspend fun load(): Session? = session.first()

    override suspend fun save(session: Session) {
        val sealed = crypto.encrypt(MaelJson.encodeToString(Session.serializer(), session).toByteArray())
        store.edit { it[SESSION] = Base64.encodeToString(sealed, Base64.NO_WRAP) }
    }

    override suspend fun clear() {
        store.edit { it.remove(SESSION) }
    }

    private fun decode(stored: String): Session? = runCatching {
        val plain = crypto.decrypt(Base64.decode(stored, Base64.NO_WRAP))
        MaelJson.decodeFromString(Session.serializer(), plain.decodeToString())
    }.getOrNull()
}

/** Seals and opens the stored session. */
interface SessionCrypto {
    fun encrypt(plain: ByteArray): ByteArray
    fun decrypt(sealed: ByteArray): ByteArray
}

/** AES-256-GCM with a non-exportable Android Keystore key. Output is `iv (12 bytes) ‖ ciphertext`. */
class KeystoreCrypto(private val alias: String = "mael_session") : SessionCrypto {
    private fun key(): SecretKey {
        val keyStore = KeyStore.getInstance(KEYSTORE).apply { load(null) }
        (keyStore.getKey(alias, null) as? SecretKey)?.let { return it }
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
        generator.init(
            KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return generator.generateKey()
    }

    override fun encrypt(plain: ByteArray): ByteArray {
        val cipher = Cipher.getInstance(TRANSFORMATION).apply { init(Cipher.ENCRYPT_MODE, key()) }
        return cipher.iv + cipher.doFinal(plain)
    }

    override fun decrypt(sealed: ByteArray): ByteArray {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, sealed, 0, IV_BYTES))
        return cipher.doFinal(sealed, IV_BYTES, sealed.size - IV_BYTES)
    }

    private companion object {
        const val KEYSTORE = "AndroidKeyStore"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val IV_BYTES = 12
    }
}
