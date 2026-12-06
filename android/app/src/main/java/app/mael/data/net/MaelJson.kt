package app.mael.data.net

import kotlinx.serialization.json.Json
import okhttp3.MediaType.Companion.toMediaType

/** The one JSON configuration for the API: tolerant of fields newer servers add. */
val MaelJson = Json {
    ignoreUnknownKeys = true
    explicitNulls = false
    encodeDefaults = true
}

/** `application/json` for request bodies. */
val JsonMedia = "application/json".toMediaType()
