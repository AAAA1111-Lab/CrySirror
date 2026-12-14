// SPDX-License-Identifier: MPL-2.0
using System;
public static class LlvmLeaf {
    public static int Mix(int a, int b, int c, int d) {
        return unchecked(((((a * 997) ^ (b << d)) + (c >> b)) * 65537
                - (int)((uint)d >> a)) ^ (~c | (-b & a)));
    }
    public static int Checked(int a,int b) => checked(a + b);
    public static void Main() {
        for (int i=0;i<512;i++) {
            int a=unchecked(i*2147483629), b=unchecked(i*15871-1), c=~a, d=i-256;
            Console.WriteLine($"{a} {b} {c} {d} {Mix(a,b,c,d)}");
        }
    }
}
