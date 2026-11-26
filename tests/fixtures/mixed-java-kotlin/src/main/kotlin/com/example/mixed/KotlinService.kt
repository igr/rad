package com.example.mixed

class KotlinService(private val name: String) {
    fun describe(): String = JavaGreeter.greetFromJava(name) + " (via Kotlin)"
}

fun tripleInKotlin(value: Int): Int = value * 3
