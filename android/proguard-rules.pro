# JNA: reflective access to Structure fields, callbacks and the native
# dispatch library; renaming any of it breaks the bridge at runtime.
-keep class com.sun.jna.** { *; }
-keepclassmembers class * extends com.sun.jna.** { public *; }
-dontwarn java.awt.**
-dontwarn com.sun.jna.**

# uniffi-generated bindings: JNA binds the native symbols by Kotlin
# method and field names, so keep the generated package intact.
-keep class uniffi.** { *; }
