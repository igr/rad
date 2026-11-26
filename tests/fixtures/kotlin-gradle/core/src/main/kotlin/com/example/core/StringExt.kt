package com.example.core

fun String.shout(): String = uppercase() + "!"

fun greetLoudly(name: String): String = "hello $name".shout()
