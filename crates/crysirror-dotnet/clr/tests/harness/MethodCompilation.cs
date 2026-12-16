// SPDX-License-Identifier: MPL-2.0
using System;

struct Pair {
    public float x,y;
    public Pair(float x,float y) {this.x=x;this.y=y;}
    public static Pair Origin {get {return new Pair(2.5f, -7f);}}
}
class Sample {
    public Pair Point {get;set;}
    public int Index {get;set;}
    static int effects;
    static int Count() {return ++effects;}
    public void Reset() {Point=Pair.Origin;Index=9;}
    public void Next() {Point=Pair.Origin;Index=Count();}
    public static int Run(int n) {
        var a=new Sample();
        var b=new Sample();
        int sum=0;
        for(int i=0;i<n;++i) {
            a.Reset();
            b.Reset();
            a.Point=new Pair(i,1);
            if(b.Point.x!=2.5f || b.Point.y!=-7f || b.Index!=9) return -1;
            b.Next();
            sum+=a.Index+b.Index;
        }
        return sum;
    }
    public static float Calc(float a,float b) {return (a+b)*b;}
    public static float Pick(float a,float b) {return a<b?a:b;}
    public static bool Greater(float a,float b) {return a>b;}
    public static int Choose(int a,int b) {return a<0?b:a+b;}
    public static int Divide(int a,int b) {return a/b;}
    public static void Main() {Console.WriteLine(Run(128));}
}
