package dev.samuelba.temoto.core.model

data class Settings(
    val haptics: Boolean = true,
    val keepScreenOn: Boolean = true,
    val countdownSound: Boolean = true,
)

/** From 0 to 1. */
data class Battery(val charge: Float, val isCharging: Boolean)
