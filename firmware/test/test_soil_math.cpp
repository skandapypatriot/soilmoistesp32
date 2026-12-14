#include <unity.h>
#include "soil_math.h"

using namespace soilsense;

void test_calibration_valid() {
    TEST_ASSERT_TRUE(calibrationValid(3200, 1400));
    TEST_ASSERT_FALSE(calibrationValid(2000, 2000)); // same
    TEST_ASSERT_FALSE(calibrationValid(2000, 2050)); // too close
}

void test_raw_to_percent_typical() {
    // dry=3200, wet=1400: raw 3200 => 0%, raw 1400 => 100%
    TEST_ASSERT_EQUAL_UINT8(0, rawToPercent(3200, 3200, 1400));
    TEST_ASSERT_EQUAL_UINT8(100, rawToPercent(1400, 3200, 1400));
    uint8_t mid = rawToPercent(2300, 3200, 1400);
    TEST_ASSERT_TRUE(mid > 45 && mid < 55);
}

void test_raw_to_percent_reversed() {
    // reversed: dry=1400, wet=3200
    TEST_ASSERT_EQUAL_UINT8(0, rawToPercent(1400, 1400, 3200));
    TEST_ASSERT_EQUAL_UINT8(100, rawToPercent(3200, 1400, 3200));
}

void test_clamp() {
    TEST_ASSERT_EQUAL_UINT8(0, rawToPercent(4000, 3200, 1400)); // below dry
    TEST_ASSERT_EQUAL_UINT8(100, rawToPercent(500, 3200, 1400)); // above wet
}

int main(int argc, char **argv) {
    UNITY_BEGIN();
    RUN_TEST(test_calibration_valid);
    RUN_TEST(test_raw_to_percent_typical);
    RUN_TEST(test_raw_to_percent_reversed);
    RUN_TEST(test_clamp);
    return UNITY_END();
}
