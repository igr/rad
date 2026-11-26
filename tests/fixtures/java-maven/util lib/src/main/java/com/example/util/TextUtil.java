package com.example.util;

import com.example.core.Greeter;

/**
 * Lives in the module directory "util lib", whose name contains a space.
 */
public final class TextUtil {
    private TextUtil() {
    }

    public static String joinWords(String first, String second) {
        return first + " " + second;
    }

    public static String politeGreeting(String name) {
        return new Greeter("Dear").greet(name);
    }
}
