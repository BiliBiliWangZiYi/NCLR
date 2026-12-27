import java.util.*;

public class TimezoneGuest {
    public static void main(String[] args) {
        System.out.print(main());
    }

    public static String main() {
        TimeZone tz = TimeZone.getDefault();
        Calendar cal = Calendar.getInstance();
        cal.setTimeInMillis(0);
        TimeZone ny = TimeZone.getTimeZone("America/New_York");
        TimeZone utc = TimeZone.getTimeZone("UTC");
        TimeZone gmt8 = TimeZone.getTimeZone("GMT+08:00");
        Locale[] locales = {
                Locale.ROOT, Locale.US, Locale.UK, Locale.CHINA, Locale.TAIWAN, Locale.JAPAN, Locale.KOREA,
                Locale.FRANCE, Locale.GERMANY, Locale.ITALY, Locale.forLanguageTag("es-ES"),
                Locale.forLanguageTag("pt-BR"), Locale.forLanguageTag("ru-RU"),
                Locale.forLanguageTag("ar-SA"), Locale.forLanguageTag("zh-HK"),
                Locale.forLanguageTag("fr"), Locale.forLanguageTag("zh-Hans-CN"),
                new Locale("zh", "CN"), new Locale("fr", "FR"),
                Locale.SIMPLIFIED_CHINESE, Locale.CANADA_FRENCH
        };
        StringBuilder localized = new StringBuilder();
        for (Locale locale : locales) {
            if (localized.length() > 0) localized.append(";");
            localized.append(locale.getLanguage()).append("-").append(locale.getCountry()).append("=")
                    .append(tz.getDisplayName(false, TimeZone.SHORT, locale)).append("/")
                    .append(tz.getDisplayName(true, TimeZone.SHORT, locale)).append("/")
                    .append(tz.getDisplayName(false, TimeZone.LONG, locale)).append("/")
                    .append(tz.getDisplayName(true, TimeZone.LONG, locale));
        }
        String nyLocalized = ny.getDisplayName(false, TimeZone.SHORT, Locale.CHINA) + "/"
                + ny.getDisplayName(true, TimeZone.SHORT, Locale.CHINA) + "/"
                + ny.getDisplayName(false, TimeZone.LONG, Locale.CHINA) + "/"
                + ny.getDisplayName(true, TimeZone.LONG, Locale.CHINA) + "|"
                + ny.getDisplayName(false, TimeZone.LONG, Locale.FRANCE) + "|"
                + ny.getDisplayName(false, TimeZone.SHORT, Locale.GERMANY) + "|"
                + ny.getDisplayName(false, TimeZone.LONG, Locale.JAPAN);
        String fixedLocalized = utc.getDisplayName(false, TimeZone.LONG, Locale.CHINA) + "|"
                + utc.getDisplayName(false, TimeZone.SHORT, Locale.CHINA) + "|"
                + gmt8.getDisplayName(false, TimeZone.LONG, Locale.CHINA) + "|"
                + gmt8.getDisplayName(false, TimeZone.SHORT, Locale.JAPAN);
        String defaultLocalized = tz.getDisplayName(false, TimeZone.LONG) + "|"
                + tz.getDisplayName(false, TimeZone.SHORT);
        return tz.getID() + "|" + tz.getRawOffset() + "|" + tz.getOffset(0) + "|"
                + tz.getOffset(1234567890123L) + "|"
                + tz.getDisplayName(false, TimeZone.SHORT, Locale.US) + "|"
                + tz.getDisplayName(false, TimeZone.LONG, Locale.US) + "|"
                + new Date(0).toString() + "|" + cal.get(Calendar.YEAR) + ":" + cal.get(Calendar.MONTH) + ":"
                + cal.get(Calendar.DAY_OF_MONTH) + ":" + cal.get(Calendar.HOUR_OF_DAY) + ":"
                + cal.getTimeZone().getID() + "|" + localized + "|" + nyLocalized + "|"
                + fixedLocalized + "|" + defaultLocalized;
    }
}
