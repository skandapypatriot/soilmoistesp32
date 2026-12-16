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

void test_threshold_ordering_and_boundaries() {
    TEST_ASSERT_TRUE(thresholdsValid(30, 40, 80));
    TEST_ASSERT_FALSE(thresholdsValid(40, 40, 80));
    TEST_ASSERT_FALSE(thresholdsValid(30, 80, 80));
    TEST_ASSERT_TRUE(thresholdsValid(30, 100, 100));
    TEST_ASSERT_FALSE(thresholdsValid(30, 40, 101));

    bool dryLatched = false;
    TEST_ASSERT_EQUAL(static_cast<int>(MoistureBand::Dry),
                      static_cast<int>(classifyMoisture(30, 30, 40, 80, dryLatched)));
    TEST_ASSERT_EQUAL(static_cast<int>(MoistureBand::Dry),
                      static_cast<int>(classifyMoisture(39, 30, 40, 80, dryLatched)));
    TEST_ASSERT_EQUAL(static_cast<int>(MoistureBand::Ok),
                      static_cast<int>(classifyMoisture(40, 30, 40, 80, dryLatched)));
    TEST_ASSERT_EQUAL(static_cast<int>(MoistureBand::Ok),
                      static_cast<int>(classifyMoisture(79, 30, 40, 80, dryLatched)));
    TEST_ASSERT_EQUAL(static_cast<int>(MoistureBand::Wet),
                      static_cast<int>(classifyMoisture(80, 30, 40, 80, dryLatched)));
}

void test_rail_disconnect_debounce() {
    RailDisconnectDebouncer detector;
    TEST_ASSERT_FALSE(detector.update(true));
    TEST_ASSERT_FALSE(detector.update(false));
    TEST_ASSERT_FALSE(detector.update(true));
    TEST_ASSERT_FALSE(detector.update(true));
    TEST_ASSERT_TRUE(detector.update(true));
    TEST_ASSERT_TRUE(detector.update(false));
    TEST_ASSERT_TRUE(detector.update(false));
    TEST_ASSERT_FALSE(detector.update(false));
}

int main(int argc, char **argv) {
    UNITY_BEGIN();
    RUN_TEST(test_calibration_valid);
    RUN_TEST(test_raw_to_percent_typical);
    RUN_TEST(test_raw_to_percent_reversed);
    RUN_TEST(test_clamp);
    RUN_TEST(test_threshold_ordering_and_boundaries);
    RUN_TEST(test_rail_disconnect_debounce);
    return UNITY_END();
}
