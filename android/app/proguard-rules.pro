# JNA finds native methods, structures and callbacks by reflection.
-dontwarn java.awt.**
-keep class com.sun.jna.** { *; }
-keepclassmembers class * extends com.sun.jna.** { public *; }

# The UniFFI bindings are JNA structures and callbacks named after the Rust core.
-keep class io.github.mohamadadithya.holypdf.core.** { *; }
