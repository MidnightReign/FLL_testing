from pybricks.hubs import PrimeHub
from pybricks.pupdevices import Motor, ColorSensor, UltrasonicSensor, ForceSensor
from pybricks.parameters import Button, Color, Direction, Port, Side, Stop
from pybricks.robotics import DriveBase
from pybricks.tools import wait, StopWatch

hub = PrimeHub()

#define left and right motor variable
left_motor = Motor(Port.B,Direction.COUNTERCLOCKWISE)
right_motor = Motor(Port.F,Direction.CLOCKWISE)
right_lift_motor=Motor(Port.A)
#Motor_.run_angle(speed, angle)

#define the robot with wheel and axle track
robot= DriveBase (left_motor,right_motor,wheel_diameter=60,axle_track=133)
robot.use_gyro(False)



robot.settings(500)

# Need to verify distance.  Left off here.  The lifting mechanism was working well.
robot.straight(880)

# Drop slowly
right_lift_motor.run_angle(100,-120)
wait(500)
# Flick fast
right_lift_motor.run_angle(1000,200)

# Optional return to original angle
right_lift_motor.run_angle(100, -80)

robot.settings(1000)
robot.straight(-870)