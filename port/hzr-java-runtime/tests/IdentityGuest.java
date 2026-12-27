public class IdentityGuest {
    static class HashOnly {
        int value;
        HashOnly(int value) { this.value = value; }
        public int hashCode() { return value; }
    }

    static class HashChild extends HashOnly {
        HashChild(int value) { super(value); }
    }

    static class ToStringOnly {
        public String toString() { return "custom"; }
    }

    static class Both {
        public int hashCode() { return 7; }
        public String toString() { return "both"; }
    }

    static class ThrowingHash {
        public int hashCode() { throw new RuntimeException("hashCode called"); }
    }

    public static String main() {
        HashOnly h42 = new HashOnly(42);
        HashOnly h0 = new HashOnly(0);
        HashOnly hNeg = new HashOnly(-1);
        HashOnly hMin = new HashOnly(Integer.MIN_VALUE);
        HashChild child = new HashChild(99);
        ToStringOnly t = new ToStringOnly();
        Both both = new Both();
        ThrowingHash throwing = new ThrowingHash();
        Object o = new Object();
        int[] ints = new int[]{1, 2};
        String[] strings = new String[]{"x"};
        int identity = System.identityHashCode(o);
        int throwingIdentity = System.identityHashCode(throwing);
        String throwingToString;
        try {
            throwingToString = throwing.toString();
        } catch (RuntimeException ex) {
            throwingToString = "threw";
        }
        return h42.toString() + "|" + h0.toString() + "|" + hNeg.toString() + "|" + hMin.toString()
                + "|" + child.toString() + "|" + t.toString() + "|" + both.toString() + "|" + both.hashCode()
                + "|" + throwingToString
                + "|" + (throwingIdentity == System.identityHashCode(throwing))
                + "|" + (System.identityHashCode(null) == 0)
                + "|" + (o.hashCode() == identity)
                + "|" + (System.identityHashCode(o) == identity)
                + "|" + o.toString().equals("java.lang.Object@" + Integer.toHexString(identity))
                + "|" + ints.toString().startsWith("[I@")
                + "|" + strings.toString().startsWith("[Ljava.lang.String;@")
                + "|" + ints.getClass().getName();
    }

    public static void main(String[] args) {
        System.out.println(main());
    }
}
