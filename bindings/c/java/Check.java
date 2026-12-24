// Calls Tegas from Java with the foreign function API, without any library.
//
//   java -Dtegas.library=PATH/libtegas_c.dylib Check.java report.tegas
//
// Java 22 or newer. On Java 21 add: --enable-preview --source 21

import java.lang.foreign.Arena;
import java.lang.foreign.FunctionDescriptor;
import java.lang.foreign.Linker;
import java.lang.foreign.MemorySegment;
import java.lang.foreign.SymbolLookup;
import java.lang.invoke.MethodHandle;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Base64;

import static java.lang.foreign.ValueLayout.ADDRESS;
import static java.lang.foreign.ValueLayout.JAVA_BYTE;
import static java.lang.foreign.ValueLayout.JAVA_INT;
import static java.lang.foreign.ValueLayout.JAVA_LONG;

public class Check {
    public static void main(String[] args) throws Throwable {
        String document = Base64.getEncoder().encodeToString(Files.readAllBytes(Path.of(args[0])));
        System.out.println(call("{\"op\":\"check\",\"document\":\"" + document + "\"}"));
    }

    /** One request of tegas-api, one answer. */
    static String call(String request) throws Throwable {
        try (Arena arena = Arena.ofConfined()) {
            Linker linker = Linker.nativeLinker();
            SymbolLookup library =
                    SymbolLookup.libraryLookup(Path.of(System.getProperty("tegas.library")), arena);
            // size_t is JAVA_LONG: a 64-bit platform is assumed.
            MethodHandle callHandle = linker.downcallHandle(
                    library.find("tegas_call").orElseThrow(),
                    FunctionDescriptor.of(JAVA_LONG, ADDRESS, JAVA_LONG));
            MethodHandle answerHandle = linker.downcallHandle(
                    library.find("tegas_answer").orElseThrow(),
                    FunctionDescriptor.of(ADDRESS, JAVA_LONG, ADDRESS));
            MethodHandle freeHandle = linker.downcallHandle(
                    library.find("tegas_free").orElseThrow(),
                    FunctionDescriptor.of(JAVA_INT, JAVA_LONG));

            byte[] bytes = request.getBytes(StandardCharsets.UTF_8);
            MemorySegment in = arena.allocate(bytes.length);
            MemorySegment.copy(bytes, 0, in, JAVA_BYTE, 0, bytes.length);
            long number = (long) callHandle.invokeExact(in, (long) bytes.length);
            try {
                MemorySegment length = arena.allocate(JAVA_LONG);
                MemorySegment out = (MemorySegment) answerHandle.invokeExact(number, length);
                byte[] answer = out.reinterpret(length.get(JAVA_LONG, 0)).toArray(JAVA_BYTE);
                return new String(answer, StandardCharsets.UTF_8);
            } finally {
                int freed = (int) freeHandle.invokeExact(number);
                assert freed == 1;
            }
        }
    }
}
