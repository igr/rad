package com.example.mixed;

public class JavaMain {
    public static void main(String[] args) {
        KotlinService service = new KotlinService("mixed");
        String text = service.describe();
        int value = KotlinServiceKt.tripleInKotlin(14);
        System.out.println(text + " " + value + " " + JavaGreeter.greetFromJava("direct"));
    }
}
