import java.util.*;

public class TimezoneGuest {
    public static void main(String[] args) {
        System.out.print(main());
    }

    public static String main() {
        TimeZone tz = TimeZone.getDefault();
        Calendar cal = Calendar.getInstance();
        cal.setTimeInMillis(0);
        return tz.getID() + "|" + tz.getRawOffset() + "|" + tz.getOffset(0) + "|"
                + tz.getOffset(1234567890123L) + "|"
                + tz.getDisplayName(false, TimeZone.SHORT, Locale.US) + "|"
                + tz.getDisplayName(false, TimeZone.LONG, Locale.US) + "|"
                + new Date(0).toString() + "|" + cal.get(Calendar.YEAR) + ":" + cal.get(Calendar.MONTH) + ":"
                + cal.get(Calendar.DAY_OF_MONTH) + ":" + cal.get(Calendar.HOUR_OF_DAY) + ":"
                + cal.getTimeZone().getID();
    }
}
