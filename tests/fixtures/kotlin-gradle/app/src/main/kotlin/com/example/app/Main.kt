package com.example.app

import com.example.core.Square
import com.example.core.area
import com.example.core.greetLoudly
import com.example.core.shout

fun main() {
    val loud = "hi".shout()
    val circle = area(2.0)
    val rectangle = area(3, 4)
    val square = area(Square(5))
    val rockets = "🚀🚀🚀🚀🚀🚀🚀🚀"; val boosted = rockets.shout()
    println(listOf(loud, greetLoudly("kotlin"), circle, rectangle, square, boosted).joinToString(" "))
}
