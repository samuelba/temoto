package dev.samuelba.temoto.core.model

data class Settings(
    val haptics: Boolean = true,
    val keepScreenOn: Boolean = true,
    val dimAfter: DimAfter = DimAfter.FIVE_MINUTES,
    /** Whether the touch that wakes up a dark deck also does what it does on a bright one. */
    val touchWhileDim: Boolean = true,
    val clockAfter: ClockAfter = ClockAfter.THIRTY_MINUTES,
    /** How that clock looks. Digital without one. */
    val clockDial: Dial? = null,
    /** Whether a dark deck lights up when the computer turns the page. */
    val wakeOnTurn: Boolean = true,
    val countdownSound: Boolean = true,
    /** Whether the user was asked to let countdowns ring while the app is closed. That is done once. */
    val wasAskedToRing: Boolean = false,
)

/** How long nobody touches the deck before it goes dark. Only matters while the screen is kept on. */
enum class DimAfter(val minutes: Int?) {
    ONE_MINUTE(1),
    FIVE_MINUTES(5),
    FIFTEEN_MINUTES(15),
    NEVER(null),
}

/** How long nobody touches the deck before only a clock is left of it. Never if it does not even go dark. */
enum class ClockAfter(val minutes: Int?) {
    TWENTY_MINUTES(20),
    THIRTY_MINUTES(30),
    ONE_HOUR(60),
    NEVER(null),
}

/** From 0 to 1. */
data class Battery(val charge: Float, val isCharging: Boolean)
