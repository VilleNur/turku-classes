package fi.todayclasses

import androidx.compose.ui.graphics.Color

/** For days a week or more ahead; the same amber as on the computer. */
val FarLight = Color(0xFF9A5B00)
val FarDark = Color(0xFFFBBF5D)

/** The dot on a class that changed in the last week. */
val ChangeLight = Color(0xFFC85A00)
val ChangeDark = Color(0xFFFF8A2B)

/** The colours a calendar can have, for the light and the dark theme; the same as on the computer. */
val CalendarColours = mapOf(
    "blue" to (Color(0xFF1C6FD1) to Color(0xFF74B4FF)),
    "violet" to (Color(0xFF6D3FD1) to Color(0xFFB197FC)),
    "green" to (Color(0xFF4D7C0F) to Color(0xFFA9D65C)),
    "rose" to (Color(0xFFC2255C) to Color(0xFFF783AC)),
    "teal" to (Color(0xFF0F766E) to Color(0xFF2DD4BF)),
)
