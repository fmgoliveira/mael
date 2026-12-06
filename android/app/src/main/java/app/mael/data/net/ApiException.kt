package app.mael.data.net

import app.mael.data.proto.ApiError
import java.io.IOException

/** A non-2xx answer from the server, with its [ApiError] body when it sent one. */
class ApiException(val status: Int, val error: ApiError?) :
    IOException("HTTP $status ${error?.code ?: ""}".trim()) {
    /** Stable error code: the server's, or `http_<status>`. */
    val code: String get() = error?.code ?: "http_$status"
}
