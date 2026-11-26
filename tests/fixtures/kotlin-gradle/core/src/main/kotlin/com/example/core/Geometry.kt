package com.example.core

data class Square(val side: Int)

fun area(radius: Double): Double = Math.PI * radius * radius

fun area(width: Int, height: Int): Int = width * height

fun area(square: Square): Int = square.side * square.side
