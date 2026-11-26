package com.example.core;

/**
 * This file is stored with CRLF line endings on purpose.
 */
public final class CrlfMath {
    private CrlfMath() {
    }

    public static int triple(int value) {
        return add(value, twice(value));
    }

    static int twice(int value) {
        return value * 2;
    }

    static int add(int left, int right) {
        return left + right;
    }
}
