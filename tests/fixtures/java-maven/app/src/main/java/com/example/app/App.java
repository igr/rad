package com.example.app;

import com.example.core.CrlfMath;
import com.example.core.Greeter;
import com.example.util.TextUtil;
import org.apache.commons.lang3.StringUtils;

public class App {
    public static void main(String[] args) {
        Greeter greeter = new Greeter("Hello");
        String greeting = "héllo 世界"; String shout = greeter.greet(greeting);
        String s = "🚀"; int target = compute();
        String rockets = "🚀🚀🚀🚀🚀🚀🚀🚀"; int amplified = compute();
        String padded = StringUtils.leftPad(shout, 30);
        String joined = TextUtil.joinWords("a", TextUtil.politeGreeting("b"));
        int tripled = CrlfMath.triple(target);
        System.out.println(padded + " " + joined + " " + tripled + " " + amplified + " " + s + rockets);
    }

    /* 🚀 */ static int compute() {
        return 42;
    }
}
