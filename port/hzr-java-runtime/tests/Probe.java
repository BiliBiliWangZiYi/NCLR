import java.util.*;
import java.util.function.*;

public class Probe {
    static int touched;
    record Cell(int x, int y) {
        int score() {return x * 3 + y;}
        boolean positive() {return x > 0;}
        void touch() {touched += x;}
    }
    static class Base {
        int seed;
        Base(int n){ seed = n; }
        int offset(){return seed;}
    }
    static class Child extends Base {
        Child(int n){super(n);}
        int offset(){return seed + 3;}
    }
    static int count = 2;
    static int shift(int i) {
        return switch(i) { case 0 -> -3; case 4 -> 77; case 15 -> -22; default -> 97; };
    }
    static int dense(int i) {
        return switch(i) {case 1 -> 3; case 2 -> 4; case 3 -> 100; case 4 -> 511; default -> -1;};
    }
    public static String compute(int x) {
        Base a=new Child(x);
        int add=a.offset();
        int[][] data=new int[2][6];
        IntUnaryOperator fn=v->v*7+add;
        List<Cell> cells=new ArrayList<>();
        BiFunction<Integer,Integer,Cell> make=Cell::new;
        for(int i=0;i<6;i++) {
            data[0][i]=fn.applyAsInt(i);
            data[1][i]=shift(i)+dense(i);
            cells.add(make.apply(data[0][i],data[1][i]));
        }
        int result=0;
        for(Cell cell:cells) result+=cell.score();
        try { result+=90/x; } catch (ArithmeticException ex) { result-=27; }
        try { result+=data[0][x]; } catch(IndexOutOfBoundsException ex) {result--;}
        long packed=(((long) x)<<40) ^ 0x8c00000031L;
        return "样例🚲\0/" + result + "/" + (packed>>>3) + "/" + ++count;
    }
    public static void spin() {while(true){count++;}}
    public static int recurse(int v){return recurse(v+1);}
    public static int[] huge(){return new int[Integer.MAX_VALUE];}
    public static long clock(){return System.nanoTime();}
    public static long unsupported(){return java.lang.management.ManagementFactory.getRuntimeMXBean().getUptime();}
    interface BoolFunction { Boolean call(boolean arg); }
    static Boolean echo(Boolean arg) { return arg; }
    public static String lambdaTypes(int x) {
        Cell cell = new Cell(x, 2);
        Boolean boxed = Optional.of(cell).map(Cell::positive).orElse(false);
        int score = Optional.of(cell).map(Cell::score).orElse(-1);
        Optional.of(cell).ifPresent(Cell::touch);
        Consumer<Cell> discard = Cell::score;
        discard.accept(cell);
        Predicate<Cell> positive = Cell::positive;
        BoolFunction echo = Probe::echo;
        ToLongFunction<Cell> wide = Cell::score;
        boolean same = echo.call(positive.test(cell)) == boxed && boxed == (x > 0 ? Boolean.TRUE : Boolean.FALSE);
        return same + "/" + score + "/" + touched + "/" + wide.applyAsLong(cell);
    }
    public static void main(String[] argv) {
        if (argv.length > 0 && argv[0].equals("lambda")) {
            for (int i = 1; i < argv.length; i++) {
                System.out.println(lambdaTypes(Integer.parseInt(argv[i])));
            }
            return;
        }
        for(String arg:argv) System.out.println(compute(Integer.parseInt(arg)));
    }
}
