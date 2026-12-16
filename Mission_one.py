from pybricks.hubs import PrimeHub
from pybricks.pupdevices import Motor, ColorSensor, ColorLightMatrix,UltrasonicSensor
from pybricks.parameters import Button, Color, Direction, Port, Side, Stop
from pybricks.robotics import DriveBase
from pybricks.tools import wait, StopWatch

hub = PrimeHub()

#define left and right motor variable
left_motor = Motor(Port.B,Direction.COUNTERCLOCKWISE)
right_motor = Motor(Port.F,Direction.CLOCKWISE)

#define the robot with wheel and axle track
robot= DriveBase (left_motor,right_motor,wheel_diameter=60,axle_track=133)
robot.use_gyro(True)

color_sensor = ColorSensor(Port.D)

#mission one
robot.settings(150)


# ------- start line crossing detect
RED = [356, 93, 95]
WHITE = [10, 0, 100]
num_samples_RED = 1

line_detect = False

while True:
    robot.straight(300, wait=False)

    color = color_sensor.hsv()

    if (color.h > RED[0]-25) and (color.s > RED[1]-25) and color.v > 90:
        robot.hold()
        break

# ------- end line crossing detect

# May need to retune this for the shorter attachment
robot.straight(400)
wait(500)
robot.straight(-75)
robot.turn(25)
robot.straight(100)
robot.turn(-55)
robot.turn(45)
robot.settings(1000)
robot.straight(-600)