package dev.samuelba.temoto.core.model

data class Settings(
    val haptics: Boolean = true,
    val keepScreenOn: Boolean = true,
    val dimAfter: DimAfter = DimAfter.FIVE_MINUTES,
    val countdownSound: Boolean = true,
)

/** How long nobody touches the deck before it goes dark. Only matters while the screen is kept on. */
enum class DimAfter(val minutes: Int?) {
    ONE_MINUTE(1),
    FIVE_MINUTES(5),
    FIFTEEN_MINUTES(15),
    NEVER(null),
}

/** From 0 to 1. */
data class Battery(val charge: Float, val isCharging: Boolean)
