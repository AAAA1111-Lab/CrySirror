// Original test inputs for unity-clr. No Unity source code is included.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace Fixtures
{
    public interface IScale { int Scale(int n); }
    public class Base
    {
        public int X;
        public Base(int x) { X = x; }
        public virtual int Compute(int n) { return X + n; }
    }
    public class Derived : Base, IScale
    {
        public Derived(int x) : base(x) { }
        public override int Compute(int n) { return X * n; }
        public int Scale(int n) { return Compute(n) + 1; }
    }
    public struct Pair { public int X; public int Y; }
    public struct RefPair { public Base Object; public int Number; }
    public class Box<T>
    {
        public T Item;
        public Box(T item) { Item = item; }
        public T Get() { return Item; }
        public void Set(T item) { Item = item; }
    }
    public static class GenericState<T> { public static int Count; }
    public enum Color : short { Red = 3, Blue = 7 }
    public class Node { public int Value; public Node Next; }
    public class Events
    {
        public event Action<int> Changed;
        public void Fire(int n) { if (Changed != null) Changed(n); }
    }
    public static class StaticOnce
    {
        public static int Count;
        public static int Value;
        static StaticOnce() { Count++; Value = 37; }
    }

    public static class Cases
    {
        private static int trace;
        private static int field;
        public static int Arithmetic() { int x = 7; int y = 5; return x * y + x; }
        public static int ArithmeticArgs(int x, int y) { return x * 3 + (y << 2) - (x & y); }
        public static int Factorial(int n) { int p = 1; for (int i = 2; i <= n; ++i) p *= i; return p; }
        public static int SumLoop(int n) { int sum = 0; while (n > 0) { sum += n; --n; } return sum; }
        public static int Fibonacci(int n) { return n < 2 ? n : Fibonacci(n - 1) + Fibonacci(n - 2); }
        public static int Switch(int n)
        {
            switch (n) { case 0: return 11; case 1: return 22; case 2: return 33; case 3: return 44; default: return -7; }
        }
        public static int SignedUnsigned() { uint a = 0xffffffffU; int b = -1; return (a > 7 ? 10 : 0) + (b < 0 ? 1 : 0); }
        public static int ShiftMask() { int x = 3; int shift = 33; return x << shift; }
        public static int UncheckedOverflow() { int x = int.MaxValue; return unchecked(x + 1); }
        public static int CheckedOverflow() { try { int x = int.MaxValue; return checked(x + 1); } catch (OverflowException) { return 91; } }
        public static long LongArithmetic() { long a = 3000000000L; return a * 3 + 7; }
        public static int FloatingPoint() { double a = 3.5; float b = 2.0f; return (int)(a * b * 10.0); }
        public static int NaNComparison() { double x = double.NaN; return (x == x ? 1 : 0) + (x != x ? 2 : 0) + (x < 1 ? 4 : 0); }
        public static int DivideByZero() { try { int n = 0; return 4 / n; } catch (DivideByZeroException) { return 92; } }
        public static int StaticField() { field = 7; field += 9; return field; }
        public static int InstanceField() { var b = new Base(8); b.X += 5; return b.X; }
        public static int VirtualCall() { Base b = new Derived(6); return b.Compute(7); }
        public static int InterfaceCall() { IScale b = new Derived(6); return b.Scale(7); }
        public static int TypeChecks() { object b = new Derived(6); return (b is Base ? 1 : 0) + (b is IScale ? 2 : 0) + (b is string ? 4 : 0); }
        public static int InvalidCast() { try { object x = new Base(1); return ((Derived)x).X; } catch (InvalidCastException) { return 93; } }
        public static int NullCall() { try { Base x = null; return x.Compute(4); } catch (NullReferenceException) { return 94; } }
        public static int StructCopy() { Pair a = new Pair { X = 3, Y = 4 }; Pair b = a; b.X = 12; return a.X * 100 + b.X; }
        private static void Increment(ref int x) { x += 5; }
        public static int LocalByRef() { int n = 8; Increment(ref n); return n; }
        public static int FieldByRef() { var n = new Base(9); Increment(ref n.X); return n.X; }
        public static int StructByRef() { Pair p = new Pair { X = 10, Y = 1 }; Increment(ref p.X); return p.X + p.Y; }
        public static int ArrayByRef() { int[] a = new int[] { 2, 4, 6 }; Increment(ref a[1]); return a[1]; }
        public static int BoxedStruct() { Pair p = new Pair { X = 5, Y = 6 }; object o = p; p.X = 9; Pair q = (Pair)o; return q.X * 10 + q.Y; }
        public static int BoxedInteger() { object n = 17; return (int)n; }
        public static int EnumRoundtrip() { Color c = Color.Blue; object x = c; return (int)(Color)x; }
        public static T Identity<T>(T value) { return value; }
        public static int GenericIdentity() { return Identity<int>(31); }
        public static int GenericStruct() { Pair p = Identity<Pair>(new Pair { X = 13, Y = 17 }); return p.X + p.Y; }
        public static int GenericClass() { var b = new Box<int>(5); b.Set(23); return b.Get(); }
        public static int GenericReference() { var b = new Box<Base>(new Base(29)); return b.Get().X; }
        public static int GenericStaticFields() { GenericState<int>.Count = 2; GenericState<string>.Count = 7; return GenericState<int>.Count * 10 + GenericState<string>.Count; }
        public static int ArraySum() { int[] a = new int[] { 3, 5, 7, 11 }; int sum = 0; for (int i = 0; i < a.Length; i++) sum += a[i]; return sum; }
        public static int ArrayBounds() { try { int[] a = new int[2]; return a[2]; } catch (IndexOutOfRangeException) { return 95; } }
        public static int MultiDimArray() { int[,] a = new int[2, 3]; a[1, 2] = 19; return a[1, 2] + a.Length; }
        public static int ReferenceArray() { Base[] a = new Base[2]; a[0] = new Base(17); a[1] = new Derived(4); return a[0].X + a[1].Compute(3); }
        public static int StringUtf16() { string s = "A\uD83D\uDE00Z"; return (s.Length << 16) | s[2]; }
        public static int StringConcat() { string a = "hello"; string b = "world"; return (a + " " + b).Length; }
        public static int StringEquality() { string a = "hello"; string b = "he" + "llo"; return a == b ? 1 : 0; }
        public static int StringSubstring() { return "abcdef".Substring(2, 3).Length; }
        public static int DelegateCall() { Func<int, int> f = x => x * 3; return f(14); }
        public static int CapturedLambda() { int n = 7; Func<int, int> f = x => x + n; n = 9; return f(8); }
        public static int MulticastDelegate() { trace = 0; Action<int> a = x => trace += x; a += x => trace += x * 10; a(3); return trace; }
        public static int EventCallback() { trace = 0; var e = new Events(); e.Changed += x => trace += x; e.Fire(12); return trace; }
        public static int TryCatchFinally() { trace = 0; try { throw new ArgumentException("expected"); } catch (ArgumentException) { trace += 2; } finally { trace += 3; } return trace; }
        private static void FilterInner() { try { throw new InvalidOperationException("filter"); } finally { trace = trace * 10 + 3; } }
        private static bool FilterTest(Exception e) { trace = trace * 10 + 1; return true; }
        public static int ExceptionFilter() { trace = 0; try { FilterInner(); } catch (Exception e) when (FilterTest(e)) { trace = trace * 10 + 2; } return trace; }
        private static void RethrowInner() { try { throw new ArgumentException("again"); } catch (ArgumentException) { throw; } }
        public static int Rethrow() { try { RethrowInner(); } catch (ArgumentException) { return 96; } return 0; }
        private static int ReturnInTry() { try { return 7; } finally { trace += 8; } }
        public static int ReturnFinally() { trace = 0; int n = ReturnInTry(); return n + trace; }
        private static IEnumerable<int> CountThree() { yield return 2; yield return 3; yield return 5; }
        public static int Iterator() { int n = 0; foreach (int x in CountThree()) n += x; return n; }
        public static int TypeInitializer() { return StaticOnce.Value + StaticOnce.Count; }
        public static int GenericList() { var a = new List<int>(); a.Add(4); a.Add(5); a.Add(6); return a[1] * 10 + a.Count; }
        public static int Dictionary() { var d = new Dictionary<string, int>(); d["first"] = 11; d["second"] = 17; return d["first"] + d["second"]; }
        public static int ReflectionName() { return typeof(Cases).Name.Length; }
        public static int ReflectionInvoke() { MethodInfo m = typeof(Cases).GetMethod("Arithmetic"); return (int)m.Invoke(null, new object[0]); }
        public static int CycleWithCollection()
        {
            Node a = new Node { Value = 21 }; Node b = new Node { Value = 22 };
            a.Next = b; b.Next = a; GC.Collect(); return a.Next.Next.Value + b.Value;
        }
        public static int StructReferenceWithCollection()
        {
            RefPair[] a = new RefPair[1]; a[0].Object = new Base(31); a[0].Number = 11;
            GC.Collect(); return a[0].Object.X + a[0].Number;
        }
        public static int LockObject() { object gate = new object(); lock (gate) { return 73; } }
        public static int IntParse() { return int.Parse("12345"); }
        public static int MathAbs() { return Math.Abs(-37); }
        public static int ArrayCopy() { int[] a = { 1, 2, 3 }; int[] b = new int[3]; Array.Copy(a, b, 3); return b[2]; }
    }
}
