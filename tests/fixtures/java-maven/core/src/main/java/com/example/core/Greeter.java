package com.example.core;

import org.apache.commons.lang3.StringUtils;

public class Greeter {
    private final String prefix;

    public Greeter(String prefix) {
        this.prefix = prefix;
    }

    public String greet(String name) {
        return prefix + ", " + StringUtils.capitalize(name) + "!";
    }

    public String greetTwice(String name) {
        return greet(name) + " " + greet(name);
    }
}
