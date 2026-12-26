package app.mael.data.proto

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// Mirrors crates/mael-proto/src/calendar.rs (`/api/v1/agenda`). Read-only: Mael never writes events.

@Serializable
enum class CalendarState {
    @SerialName("enabled") Enabled,
    @SerialName("needs_reconnect") NeedsReconnect,
    @SerialName("unsupported") Unsupported,
}

@Serializable
data class AccountCalendarStatus(
    @SerialName("account_id") val accountId: AccountId,
    val state: CalendarState,
    @SerialName("synced_at") val syncedAt: Timestamp? = null,
    val error: String? = null,
)

@Serializable
data class AgendaStatus(
    val accounts: List<AccountCalendarStatus> = emptyList(),
    @SerialName("any_enabled") val anyEnabled: Boolean = false,
)

@Serializable
enum class EventResponse {
    @SerialName("none") None,
    @SerialName("accepted") Accepted,
    @SerialName("tentative") Tentative,
    @SerialName("declined") Declined,
    @SerialName("needs_action") NeedsAction,
}

/** One event occurrence. All-day events carry the days' midnights in [tz] (UTC when unknown). */
@Serializable
data class CalendarEvent(
    val id: String,
    @SerialName("account_id") val accountId: AccountId,
    @SerialName("calendar_id") val calendarId: String,
    @SerialName("calendar_name") val calendarName: String,
    /** Index 1..12 into the account colours. */
    val color: Int,
    val title: String = "",
    @SerialName("start_ms") val startMs: Timestamp,
    @SerialName("end_ms") val endMs: Timestamp,
    val tz: String? = null,
    @SerialName("all_day") val allDay: Boolean = false,
    val location: String? = null,
    val response: EventResponse = EventResponse.None,
    val busy: Boolean = true,
    @SerialName("web_link") val webLink: String? = null,
    @SerialName("attendee_count") val attendeeCount: Int = 0,
)

@Serializable
data class Agenda(val events: List<CalendarEvent> = emptyList(), val status: AgendaStatus)

/** An event that overlaps an invitation. */
@Serializable
data class ConflictRef(
    val title: String = "",
    @SerialName("start_ms") val startMs: Timestamp,
    @SerialName("end_ms") val endMs: Timestamp,
    @SerialName("all_day") val allDay: Boolean = false,
)

@Serializable
data class FreeSlot(
    @SerialName("start_ms") val startMs: Timestamp,
    @SerialName("end_ms") val endMs: Timestamp,
)

@Serializable
data class FreeSlots(
    val slots: List<FreeSlot> = emptyList(),
    @SerialName("time_zone") val timeZone: String,
    @SerialName("synced_at") val syncedAt: Timestamp? = null,
)
